//! LE CRITÈRE DE SV-289 : une trame prise **pendant** l'emprise d'un
//! fondu, ou **après** elle, est celle du rendu entier — octet pour
//! octet, **à source lue**.
//!
//! **« À source lue » est une condition, pas une précaution.** Le chemin
//! d'aperçu substitue un proxy à la source dès que l'index en porte un
//! (SV-287, `ffmpeg/frame/proxies.rs`), et une trame servie depuis un
//! proxy **ne peut pas** être celle du rendu entier : l'écart est nommé,
//! borné et mesuré par SV-287, jamais nul. `faded::media` ne fabrique
//! aucun proxy, si bien que la substitution ne peut pas se produire —
//! mais la prémisse ne tient alors que par accident, et `source_read`
//! l'asserte à chaque cellule pour qu'elle cesse d'y tenir.
//!
//! **Ce que la géométrie doit avoir, et pourquoi.** Six clips d'une
//! seconde, un fondu une coupe sur deux — 1, 3 et 5 s. Le bloc de
//! chaîne de l'instant pris est donc `[2 ; 4)` : ni le segment
//! (`[3 ; 4)`, qui se refusait), ni le montage entier. Une géométrie
//! **entièrement** fondue rendrait le même verdict sans distinguer les
//! règles, le bloc y valant toujours `[0 ; durée)`.
//!
//! **La cadence de la source est le piège du ticket, et il est nommé.**
//! Les médias de `tests/common/faded.rs` étaient écrits à 25 i/s, la
//! cadence de leur propre timeline — le seul endroit où l'épinglage de
//! `compile/pin.rs` n'a rien à réparer. Ce fichier fait varier la
//! cadence de la source sur 12, 25, 30 et 30000/1001 i/s, et **assied
//! qu'elle diffère** de celle de la timeline là où elle doit différer :
//! sans cette prémisse, trois cellules sur quatre ne mesureraient rien.
//!
//! **Deux durées, dont une d'un nombre impair de demi-trames.**
//! `D = 1/2` s vaut 12,5 trames de demi-emprise, `D = 3/25` s en vaut
//! 1,5 — la ligne que la table de `compile/transitions/grid.rs` donne
//! fausse à 12 i/s avant le calage.
//!
//! **Le rendu entier est calculé dans la même exécution**, sur le même
//! ffmpeg et les mêmes fichiers : une table de condensés écrite un jour
//! et relue un autre ne mesure plus le compilateur.
//!
//! **Ce que ce fichier ne mesure pas, et ne mesurera pas.** Une trame
//! d'un segment qu'**aucune** emprise ne touche, sur une timeline
//! portant un fondu ailleurs : elle n'est pas celle du rendu entier, le
//! défaut est antérieur aux fondus, et c'est **SV-330**
//! (`preview/refusals.rs`).

use std::sync::Arc;

use svarog_media::{Frame, MediaIndex};
use svarog_render::{Previewed, Read};
use svarog_timeline::{
    Clip, FrameRate, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transition, TransitionKind,
};

use super::common::faded;
use super::lab;
use super::{FrameScale, Lab, RESOLUTION, StdError, TestResult, request};

/// Les cadences de source éprouvées : celle de la timeline, une plus
/// dense, une moins dense, une fractionnaire.
fn cadences() -> Result<[FrameRate; 4], Box<dyn StdError>> {
    Ok([
        FrameRate::FPS_25,
        FrameRate::new(12, 1)?,
        FrameRate::new(30, 1)?,
        FrameRate::FPS_29_97,
    ])
}

/// Les deux durées de fondu : une demi-seconde — 12,5 trames de
/// demi-emprise — et 3/25 s, dont la demi-emprise vaut **1,5** trame,
/// soit un nombre impair de demi-trames.
const DURATIONS: [(i64, u32); 2] = [(1, 2), (3, 25)];

/// Les coupes que le fondu occupe : une sur deux.
const FADED_CUTS: [i64; 3] = [1, 3, 5];

/// Ce que le rendu **entier** doit rendre : six secondes à 25 i/s.
///
/// Un littéral, jamais relu de la timeline que le code sous test
/// parcourt : c'est le seul compte que rien d'autre ne tient, et le
/// dériver le ferait dériver avec.
const FRAMES: usize = 150;

/// Les instants comparés, en trames de la timeline à 25 i/s : 76 est
/// **pendant** l'emprise de la coupe de 3 s, 90 est **après** elle dans
/// le même bloc, 50 et 74 sont dans la pièce que la coupe ferme.
const TAKEN: [i64; 4] = [50, 74, 76, 90];

/// `k / 25` s.
fn at(k: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::from_frames(k, FrameRate::FPS_25)?)
}

/// Six clips d'une seconde, un fondu de `fade` sur les coupes de
/// [`FADED_CUTS`].
///
/// Chaque clip lit sa source **depuis 1 s** : le fondu a de quoi prendre
/// sa poignée des deux côtés, sur des médias de 5 s.
fn every_other_cut(
    index: &MediaIndex,
    medias: (MediaId, MediaId),
    fade: &Transition,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    for rank in 0..6 {
        let media = if rank % 2 == 0 { medias.0 } else { medias.1 };
        let reference = index.media_ref(media).ok_or("média absent de l'index")?;
        let source = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 1)?)?;
        let clip = Clip::new(
            timeline.fresh()?,
            &reference,
            source,
            Timecode::new(rank, 1)?,
        )?;
        timeline.add_clip(track, clip)?;
    }
    let track = timeline.track_mut(track).ok_or("piste absente")?;
    for cut in FADED_CUTS {
        track.set_transition(Timecode::new(cut, 1)?, fade.clone())?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// LE CRITÈRE : sur quatre cadences de source et deux durées de fondu,
/// la trame d'aperçu est celle du rendu entier, octet pour octet.
///
/// **Ce qui le fait tomber, relevé en jouant les mutations** — `cargo
/// nextest run -p svarog-render --no-fail-fast`, profil `dev` :
///
/// 1. faire partir la borne **amont** du début de l'emprise : tombe
///    ici, sur la source à 12 i/s, `D = 1/2` s, **trame 76** — la
///    première des quatre qui soit dans un mélange ;
/// 2. `[début ; fin)` du segment, l'ancrage de SV-082 : tombe ici, et
///    avec les deux tests de `preview/refusals.rs` ;
/// 3. écrire les médias à la cadence de la timeline : le critère cesse
///    de pouvoir échouer, et l'assertion de prémisse de `faded::media`
///    le dit.
///
/// **Ce qui NE le fait PAS tomber, et qu'il ne faut pas lui
/// attribuer** : arrêter la borne **aval** à la fin de l'emprise. Cette
/// règle-là passe le critère d'octets, ici comme ailleurs ; ce qu'elle
/// casse est la **propriété** des bornes, et ses gardiens sont
/// `compile/single/chain/tests.rs::the_window_never_stops_inside_a_reach`
/// et `::a_fully_faded_montage_takes_the_whole_montage`. La table
/// complète est dans l'en-tête de `compile/single/chain.rs`.
#[test]
fn a_frame_of_a_fade_is_the_whole_render_byte_for_byte() -> TestResult {
    let Some(lab) = Lab::open("trame-fondu-octets")? else {
        return Ok(());
    };
    for cadence in cadences()? {
        let (index, first, second) =
            faded::media(&lab.binaries, &lab.dir, faded::PATTERNS, cadence)?;
        for (num, den) in DURATIONS {
            let fade = Transition {
                kind: TransitionKind::CrossFade,
                duration: Timecode::new(num, den)?,
            };
            let timeline = every_other_cut(&index, (first, second), &fade)?;
            compared(&lab, (&timeline, &index), (cadence, (num, den)))?;
        }
    }
    Ok(())
}

/// Compare chaque instant de [`TAKEN`] au rendu entier de la même
/// exécution, et vérifie que deux trames voisines se distinguent.
fn compared(lab: &Lab, on: (&Timeline, &MediaIndex), about: (FrameRate, (i64, u32))) -> TestResult {
    let (cadence, (num, den)) = about;
    let context = format!("source à {cadence:?}, D = {num}/{den} s");
    let whole = lab::rendered(lab, &lab::graph(on.0, on.1, None)?, "whole")?;
    // LE COMPTE D'ABORD. Sans lui, `whole.get(k)` réussirait quel que
    // soit ce que le rendu entier a rendu : une pièce non épinglée
    // dériverait des **deux** côtés à la fois — le bloc compile les
    // mêmes pièces avec les mêmes poignées —, la comparaison resterait
    // vraie, et « la trame d'index k » aurait cessé d'être la trame k
    // de la timeline. C'est exactement l'obstacle (b) du ticket.
    assert_eq!(
        whole.len(),
        FRAMES,
        "{context} : le rendu entier ne rend pas les trames que la timeline occupe"
    );
    let mut taken = Vec::new();
    for k in TAKEN {
        let previewed = lab.previewed(request(on, at(k)?, FrameScale::Full))?;
        source_read(&previewed, &context, k);
        let frame = previewed.frame;
        let expected = whole.get(usize::try_from(k)?).ok_or("trame absente")?;
        assert_eq!(
            (frame.width, frame.height, frame.data.len()),
            (RESOLUTION.0, RESOLUTION.1, expected.len()),
            "{context}, trame {k} : la disposition"
        );
        assert!(
            frame.data.as_ref() == expected.as_slice(),
            "{context}, trame {k} : une autre trame que celle du rendu entier"
        );
        assert_eq!(frame.pts, at(k)?, "{context}, trame {k} : l'instant calé");
        neighbours_differ(&whole, k, (&context, cadence));
        taken.push(frame);
    }
    separated(&taken, &context);
    Ok(())
}

/// La prémisse du critère : la trame vient de la **source**, jamais d'un
/// proxy.
///
/// Le chemin d'aperçu substitue un proxy dès que l'index en porte un
/// (SV-287), et une trame servie depuis un proxy ne peut pas être celle
/// du rendu entier — l'écart est borné par SV-287, il n'est pas nul.
/// `faded::media` n'en fabrique aucun, si bien que la substitution ne
/// peut pas se produire ; l'asserter empêche la prémisse de redevenir
/// accidentelle le jour où le labo en posera un.
fn source_read(previewed: &Previewed, context: &str, k: i64) {
    assert_eq!(
        previewed.read,
        Read::Source,
        "{context}, trame {k} : le critère s'entend à source lue"
    );
}

/// Les deux voisines de `k` dans le rendu entier en **diffèrent** —
/// quand la cadence de la source permet de l'exiger.
///
/// Sans ce garde, une trame d'index décalé d'un cran concorderait quand
/// même, et le critère serait vert sur une dérive d'une trame.
///
/// **Il ne s'exige qu'au-dessus de la cadence de la timeline**, et c'est
/// mesuré : à 12 i/s de source pour 25 i/s de timeline, les trames 50 et
/// 51 du rendu entier sont **la même image de source** — un pas d'une
/// trame de timeline vaut 0,48 trame de source, et n'en change pas
/// toujours. Ce n'est pas une dérive, c'est la cadence. Sur cette
/// cellule-là, ce qui garde la vacuité est le **compte** du rendu entier
/// et [`separated`].
fn neighbours_differ(whole: &[Vec<u8>], k: i64, about: (&str, FrameRate)) {
    let (context, cadence) = about;
    if i64::from(cadence.num().get()) < 25 * i64::from(cadence.den().get()) {
        return;
    }
    let index = usize::try_from(k).unwrap_or(usize::MAX);
    for other in [index.wrapping_sub(1), index + 1] {
        let (Some(here), Some(there)) = (whole.get(index), whole.get(other)) else {
            continue;
        };
        assert!(
            here != there,
            "{context} : les trames {index} et {other} du rendu entier ne se distinguent pas"
        );
    }
}

/// Les quatre trames comparées **se distinguent** deux à deux.
///
/// Sans cela, la comparaison au rendu entier serait vraie par accident :
/// deux images identiques concordent quelle que soit la fenêtre, et
/// personne ne le saurait. Les mires de `faded::PATTERNS` bougent, et
/// deux des quatre instants tombent dans l'emprise d'un mélange.
fn separated(taken: &[Arc<Frame>], context: &str) {
    for (rank, frame) in taken.iter().enumerate() {
        for other in taken.iter().skip(rank + 1) {
            assert!(
                frame.data != other.data,
                "{context} : deux des trames comparées sont identiques"
            );
        }
    }
}
