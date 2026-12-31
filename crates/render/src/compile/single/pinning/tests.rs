//! Le refus résiduel, et la paire qui montre que sa condition n'est pas
//! triviale : la **même** géométrie à un centième de seconde près, une
//! fois gardée et une fois héritée.

use std::error::Error as StdError;

use svarog_media::MediaIndex;
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transition, TransitionKind, Unvalidated,
};

use crate::compile::single::at;
use crate::compile::single::chain::Chain;
use crate::compile::tests::media::index;
use crate::compile::track::video_tracks;
use crate::compile::{fade, transitions, window};
use crate::domain::Error;

type TestResult = Result<(), Box<dyn StdError>>;

/// `num / den` secondes.
fn tc(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// La géométrie du refus résiduel, **gardée** : un fondu d'une seconde
/// sur la coupe de 2 s d'une piste vidéo de deux clips, et une piste
/// audio dont le clip finit en `sound` secondes — une frontière de pièce
/// **que le fondu ne coupe pas**.
///
/// L'emprise calée du fondu est `[1,48 ; 2,52)` : elle contient `2` et
/// `2,2` strictement, si bien que la fenêtre de tout instant du montage
/// est `[0 ; 5)` — les deux bornes sur la grille, ce que `check_range`
/// laisse passer. C'est la seule façon d'atteindre `pinning` : partout
/// ailleurs une borne de fenêtre hors trame parle la première.
fn geometry(
    sound: (i64, u32),
    fade: Transition,
) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let mut ids = IdGen::new();
    let (picture, noise): (MediaId, MediaId) = (ids.fresh()?, ids.fresh()?);
    let media = index(&[(picture, "a.mp4", 2), (noise, "b.mp4", 2)])?;
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, (640, 360))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = media.media_ref(picture).ok_or("média absent")?;
    for (from, span, position) in [((1, 1), (2, 1), (0, 1)), ((1, 1), (3, 1), (2, 1))] {
        let source = TimeRange::new(tc(from.0, from.1)?, tc(span.0, span.1)?)?;
        let clip = Clip::new(
            timeline.fresh()?,
            &reference,
            source,
            tc(position.0, position.1)?,
        )?;
        timeline.add_clip(video, clip)?;
    }
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(tc(2, 1)?, fade)?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let reference = media.media_ref(noise).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, tc(sound.0, sound.1)?)?;
    let clip = Clip::new(timeline.fresh()?, &reference, source, Timecode::ZERO)?;
    timeline.add_clip(audio, clip)?;
    timeline.check_invariants()?;
    Ok((timeline, media))
}

/// Un fondu en croix de `num / den` secondes.
fn fade(num: i64, den: u32) -> Result<Transition, Box<dyn StdError>> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: tc(num, den)?,
    })
}

/// La même géométrie relue **sans ses règles**, le clip audio porté de
/// 2,2 s à 2,21 s : une borne de pièce hors trame, à l'intérieur de la
/// fenêtre.
fn legacy() -> Result<Timeline, Box<dyn StdError>> {
    let written = serde_json::to_string(&geometry((11, 5), fade(1, 1)?)?.0)?;
    let broken = written.replace(r#""duration":"11/5""#, r#""duration":"221/100""#);
    assert_ne!(broken, written, "le clip audio n'a pas été trouvé");
    let timeline = Timeline::try_from(serde_json::from_str::<Unvalidated>(&broken)?)?;
    assert!(
        !timeline.validate().is_empty(),
        "la relecture rapporte la borne hors trame sans la corriger"
    );
    Ok(timeline)
}

/// Une borne **intérieure** hors trame est refusée, en nommant la trame.
///
/// Les deux bornes de la fenêtre, elles, sont sur la grille : `check_range`
/// passe, et c'est `pin::frames` qui parle — la pièce `[2 ; 2,21)` porte
/// la tête de 0,52 s du fondu et vaut donc 0,73 s, soit 18,25 trames.
///
/// Deux mutations le font tomber. **Retirer la condition** : la trame se
/// rendrait, alors que la branche de cette pièce perd `tpad` et son
/// `trim` de queue au rendu entier (`compile/pin.rs`) et que l'index ne
/// désigne plus la même image des deux côtés. **Conditionner à `D`** : le
/// test ci-dessous tombe.
///
/// **Les deux instants ne sont pas interchangeables, et c'est la marge
/// large de l'en-tête qu'ils gardent.** 1 s précède la pièce fautive
/// `[2 ; 2,21)`, 3 s la suit. La règle stricte — ne juger que les parts
/// qui commencent au plus tard à l'instant demandé — refuserait le
/// second et **rendrait** le premier : c'est cette assertion-là qui
/// tombe si l'on resserre la boucle de [`super::checked`].
#[test]
fn a_legacy_interior_bound_is_refused_by_its_frame() -> TestResult {
    let timeline = legacy()?;
    for instant in [tc(1, 1)?, tc(3, 1)?] {
        let refused = at(&timeline, instant);
        assert!(
            matches!(
                refused,
                Err(Error::RangeOffFrame {
                    at, ..
                }) if at == tc(221, 100)?
            ),
            "{instant:?} : {refused:?}"
        );
        assert_eq!(
            refused.err().map(|error| error.to_string()),
            Some(
                "intervalle [2/1, 221/100) : 221/100 s ne tombe pas sur une trame de 1/25 s ; \
                 la trame précédente commence à 11/5 s"
                    .to_owned()
            ),
            "{instant:?}"
        );
    }
    Ok(())
}

/// Les parts que [`super::parts`] pose sont **exactement** celles que le
/// graphe construit (`compile/fade.rs::runs`).
///
/// C'est une **seconde écriture** de la règle de pose des poignées :
/// `parts` compare les bornes de pièce aux coupes que `chain.rs`
/// connaît, `fade::runs` la tire de la structure des suites. Les deux
/// doivent rester d'accord, sans quoi le refus résiduel se prononcerait
/// sur une géométrie de branche qui n'est pas celle qu'on rend — et
/// rien ne les liait.
///
/// La géométrie porte trois des quatre formes de part — la pièce
/// `[0 ; 2)` reçoit une **queue**, `[2 ; 2,2)` une **tête**, `[2,2 ; 5)`
/// aucune poignée — et, ce qui compte autant, une frontière de pièce que
/// **rien ne fonde** : 2,2 s est la fin du clip de la piste **audio**,
/// et ni `parts` ni `fade::runs` ne doit y poser quoi que ce soit. La
/// forme à deux poignées demande deux fondus voisins, qui appartiennent
/// à `chain/tests.rs`. L'assertion de non-vacuité garde le reste : sans
/// poignée posée, l'égalité serait vraie sans rien mesurer.
#[test]
fn the_parts_of_the_window_are_those_the_graph_builds() -> TestResult {
    let (timeline, media) = geometry((11, 5), fade(1, 1)?)?;
    let segments = timeline.segments()?;
    let single = at(&timeline, tc(1, 1)?)?;
    let pieces = window::pieces(&segments, Some(single.window))?;
    let chain = Chain::of(&timeline, &segments)?;
    let video = *chain.videos().first().ok_or("aucune piste vidéo")?;
    let mine = super::parts(&chain, video, &pieces)?;
    let theirs = built(&timeline, &media, (&pieces, single.window))?;
    assert_eq!(shown(&mine), shown(&theirs));
    assert!(
        mine.iter()
            .any(|part| part.head.is_some() || part.tail.is_some()),
        "aucune poignée posée : l'égalité ne mesure rien — {:?}",
        shown(&mine)
    );
    Ok(())
}

/// Les parts que `compile/fade.rs` construit pour la piste vidéo, dans
/// l'ordre des pièces.
fn built(
    timeline: &Timeline,
    media: &MediaIndex,
    on: (&[TimeRange], TimeRange),
) -> Result<Vec<fade::Part>, Box<dyn StdError>> {
    let (pieces, window) = on;
    let whole = TimeRange::new(Timecode::ZERO, timeline.duration())?;
    let plan = transitions::plan(
        timeline,
        transitions::Planning {
            pieces: pieces.to_vec(),
            rendered: window,
            whole,
            rate: timeline.settings().frame_rate(),
            media,
        },
    )?;
    let video = video_tracks(timeline)?
        .first()
        .ok_or("aucune piste vidéo")?
        .id();
    Ok(fade::runs(pieces, plan.fades(video))
        .into_iter()
        .flat_map(|run| run.parts)
        .collect())
}

/// Les parts écrites, pour que l'échec dise laquelle diffère.
fn shown(parts: &[fade::Part]) -> Vec<String> {
    parts
        .iter()
        .map(|part| {
            format!(
                "{:?} tête {:?} queue {:?}",
                part.range, part.head, part.tail
            )
        })
        .collect()
}

/// Sur une timeline gardée, **aucune durée de fondu** n'est refusée : la
/// condition est vide, et toute garde portant sur `D` ferait tomber ce
/// test.
///
/// Les huit durées sont celles de la table de `transitions/grid.rs`,
/// dont `1/25`, `3/25` et `1/4` s — un nombre **impair** de demi-trames
/// pour les deux dernières.
#[test]
fn a_guarded_fade_is_never_refused_whatever_its_duration() -> TestResult {
    for (num, den) in [
        (2, 25),
        (2, 5),
        (1, 25),
        (3, 25),
        (1, 4),
        (1, 2),
        (1, 1),
        (3, 2),
    ] {
        let (timeline, _) = geometry((11, 5), fade(num, den)?)?;
        let single = at(&timeline, tc(1, 1)?)?;
        assert_eq!(single.at, tc(1, 1)?, "D = {num}/{den} s");
    }
    Ok(())
}
