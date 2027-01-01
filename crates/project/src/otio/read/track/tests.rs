//! Le curseur d'une piste : où chaque enfant tombe ; `frame` tient le cadre
//! qui l'entoure.
//!
//! Les attendus sont recopiés à la main, les sommes écrites en clair dans les
//! commentaires avec ce que l'autre règle de position rendrait.
//!
//! **Une seule épreuve dérive son attendu, et elle le dit** :
//! `the_place_a_clip_takes_is_the_one_the_domain_computes` tient ensemble
//! l'emprise écrite dans `track.rs` et `Clip::timeline_range`, donc elle ne peut
//! pas tomber si les deux dérivent ensemble. C'est son objet, et sa jumelle
//! écrite à la main — `a_clip_at_double_speed_keeps_the_next_item_in_place`,
//! **3 s à la main** — est juste au-dessus : la couverture ne dépend pas d'elle.

use std::error::Error as StdError;

use svarog_timeline::{Clip, TimeRange, TransitionKind};

use super::*;

mod frame;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document : la première piste de la pile.
const AT: &str = "tracks.children[0]";

/// La vitesse normale, telle que `time_scalar` l'écrirait.
const NORMAL: &str = "1.0";

/// Un `RationalTime.1` de `count` images à 25 par seconde.
fn images(count: i64) -> String {
    format!(r#"{{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":{count}}}"#)
}

/// Un `TimeRange.1`, ses deux bornes en images.
fn range(start: i64, duration: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}}"#,
        images(start),
        images(duration)
    )
}

/// Un trou de `duration` images, dont le `start_time` écrit vaut `start` : nos
/// fichiers y mettent le curseur absolu de la timeline, ceux de la
/// bibliothèque de référence zéro.
fn gap(start: i64, duration: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Gap.1","metadata":{{}},"name":"","source_range":{},
        "effects":[],"markers":[],"enabled":true}}"#,
        range(start, duration)
    )
}

/// Un clip jouant les `duration` premières images de son média à la vitesse
/// `speed`, tel que l'export l'écrit : l'effet n'y est que si la vitesse n'est
/// pas la normale.
fn clip(name: &str, duration: i64, speed: &str) -> String {
    let effects = if speed == NORMAL {
        String::new()
    } else {
        format!(
            r#"{{"OTIO_SCHEMA":"LinearTimeWarp.1","metadata":{{}},"name":"",
            "effect_name":"","time_scalar":{speed}}}"#
        )
    };
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{{}},"name":"{name}","source_range":{},
        "effects":[{effects}],"markers":[],"enabled":true,
        "media_reference":{{"OTIO_SCHEMA":"MissingReference.1","available_range":null}}}}"#,
        range(0, duration)
    )
}

/// Un fondu enchaîné mordant `before` et `after` images de chaque côté de sa
/// coupe.
fn fade(before: i64, after: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Transition.1","metadata":{{"svarog":{{"kind":"CrossFade"}}}},
        "name":"","transition_type":"SMPTE_Dissolve","in_offset":{},"out_offset":{}}}"#,
        images(before),
        images(after)
    )
}

/// Une piste telle que l'export l'écrit, ses enfants donnés.
fn track(children: &[String]) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Track.1",
        "metadata":{{"svarog":{{"id":2,"kind":"Video","locked":false}}}},
        "name":"V1","source_range":null,"effects":[],"markers":[],"enabled":true,
        "children":[{}],"kind":"Video"}}"#,
        children.join(",")
    )
}

/// L'objet de la piste qu'écrit ce texte.
fn written(json: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(json)?)
}

/// La piste remise en place, et ce qu'elle laisse.
fn lay(object: &Value) -> Result<(Laid<'_>, Vec<Dropped>), Box<dyn StdError>> {
    let mut dropped = Vec::new();
    let laid = Track::read(object, AT)?.lay(AT, &mut dropped)?;
    Ok((laid, dropped))
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(object: &Value) -> Result<Error, Box<dyn StdError>> {
    let mut dropped = Vec::new();
    match Track::read(object, AT).and_then(|track| track.lay(AT, &mut dropped).map(|_| ())) {
        Ok(()) => Err("accepté".into()),
        Err(error) => Ok(error),
    }
}

/// Les places des clips de la piste, dans l'ordre de la suite.
fn positions(laid: &Laid<'_>) -> Vec<Timecode> {
    laid.clips.iter().map(|clip| clip.at).collect()
}

/// Un trou de tête pose le premier clip : le curseur compte ce que la piste ne
/// porte pas comme ce qu'elle porte. Un curseur qui ne compterait que les
/// clips mettrait celui-ci à zéro.
#[test]
fn a_leading_gap_places_the_first_clip() -> TestResult {
    let object = written(&track(&[gap(0, 25), clip("plan", 50, NORMAL)]))?;
    let (laid, dropped) = lay(&object)?;
    assert_eq!(positions(&laid), vec![Timecode::new(1, 1)?]);
    let first = laid.clips.first().ok_or("premier clip absent")?;
    assert_eq!(first.source.start(), Timecode::new(0, 1)?);
    assert_eq!(first.source.duration(), Timecode::new(2, 1)?);
    assert_eq!(first.speed, Ratio::new(1, 1)?);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// **L'épreuve de la règle de position.** Un clip de 2 s de source à vitesse 2
/// n'occupe qu'une seconde de piste : posé à 1 s par le trou de tête, il finit
/// à 2 s, le trou d'une seconde qui suit porte le curseur à 3 s, et c'est là
/// que commence le clip suivant. **3 s, écrit à la main.**
///
/// L'accumulation des durées écrites — la règle de la bibliothèque de
/// référence, mesurée — rendrait 1 + 2 + 1 = **4 s**. Aucune fixture ne porte
/// de vitesse : sans cette épreuve, les deux règles sont indiscernables.
#[test]
fn a_clip_at_double_speed_keeps_the_next_item_in_place() -> TestResult {
    let children = [
        gap(0, 25),
        clip("rapide", 50, "2.0"),
        gap(0, 25),
        clip("suite", 25, NORMAL),
    ];
    let object = written(&track(&children))?;
    let (laid, _) = lay(&object)?;
    assert_eq!(
        positions(&laid),
        vec![Timecode::new(1, 1)?, Timecode::new(3, 1)?]
    );
    Ok(())
}

/// La place que prend un clip est celle que le domaine calcule : l'épreuve
/// tient ensemble l'emprise écrite ici et [`Clip::timeline_range`]. Tout ce
/// qu'elle donne au domaine est écrit à la main ; seule la règle vient de lui.
#[test]
fn the_place_a_clip_takes_is_the_one_the_domain_computes() -> TestResult {
    let children = [
        gap(0, 25),
        clip("rapide", 50, "2.0"),
        gap(0, 25),
        clip("suite", 25, NORMAL),
    ];
    let object = written(&track(&children))?;
    let (laid, _) = lay(&object)?;
    let rapide = Clip {
        id: serde_json::from_str("1")?,
        media: serde_json::from_str("2")?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
        position: Timecode::new(1, 1)?,
        speed: Ratio::new(2, 1)?,
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    let after = rapide.timeline_range()?.end();
    let next = after.checked_add(Timecode::new(1, 1)?)?;
    assert_eq!(positions(&laid), vec![Timecode::new(1, 1)?, next]);
    Ok(())
}

/// Le `start_time` d'un trou ne place rien : les deux écritures mesurées — le
/// curseur absolu sous notre plume, zéro sous celle de la bibliothèque de
/// référence — rendent les mêmes places. Les lire mettrait le second clip à
/// 1 s dans un cas et à 0 s dans l'autre.
#[test]
fn a_gap_is_read_by_its_duration_whoever_wrote_its_start() -> TestResult {
    let expected = vec![Timecode::new(0, 1)?, Timecode::new(2, 1)?];
    for start in [0, 25] {
        let children = [
            clip("premier", 25, NORMAL),
            gap(start, 25),
            clip("second", 25, NORMAL),
        ];
        let object = written(&track(&children))?;
        let (laid, _) = lay(&object)?;
        assert_eq!(positions(&laid), expected, "start_time {start}");
    }
    Ok(())
}

/// Un trou de queue ne crée pas d'item : l'export en met un sur chaque piste
/// pour qu'elles aient toutes la même longueur, et le relire en clip
/// fantôme ajouterait un plan à chaque aller-retour.
#[test]
fn a_trailing_gap_does_not_create_an_item() -> TestResult {
    let object = written(&track(&[clip("plan", 25, NORMAL), gap(25, 100)]))?;
    let (laid, dropped) = lay(&object)?;
    assert_eq!(positions(&laid), vec![Timecode::new(0, 1)?]);
    assert!(laid.transitions.is_empty(), "{:?}", laid.transitions);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Une transition se pose sur la coupe du clip qui la **suit** — le précédent
/// y finit. L'attacher au clip sortant la mettrait à 0 s ; la poser après
/// l'entrant, à 2 s.
#[test]
fn a_transition_sits_on_the_cut_of_the_clip_that_follows_it() -> TestResult {
    let children = [
        clip("premier", 25, NORMAL),
        fade(6, 6),
        clip("second", 25, NORMAL),
    ];
    let object = written(&track(&children))?;
    let (laid, dropped) = lay(&object)?;
    let cut = Timecode::new(1, 1)?;
    let found = laid.transitions.get(&cut).ok_or("aucune coupe en 1 s")?;
    assert_eq!(laid.transitions.len(), 1, "{:?}", laid.transitions);
    assert_eq!(found.fade.kind, TransitionKind::CrossFade);
    assert_eq!(found.fade.duration, Timecode::new(12, 25)?);
    // La place du fondu dans le document : le rang 1 de la suite, retenu pour
    // que le rapport puisse le nommer si le domaine refuse de le poser.
    assert_eq!(found.place, "tracks.children[0].children[1]");
    assert_eq!(positions(&laid), vec![Timecode::new(0, 1)?, cut]);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Deux transitions sur une coupe sont un refus : une piste du montage n'en
/// porte qu'une, et garder la dernière en perdrait une sans le dire.
#[test]
fn two_transitions_on_one_cut_are_refused() -> TestResult {
    let children = [
        clip("premier", 25, NORMAL),
        fade(6, 6),
        fade(3, 3),
        clip("second", 25, NORMAL),
    ];
    let object = written(&track(&children))?;
    assert_eq!(
        refused(&object)?.to_string(),
        "import OTIO : tracks.children[0].children[2] : deux transitions sur une même coupe"
    );
    Ok(())
}

/// Chaque clip sort avec l'objet dont il vient : la passe qui résout les
/// médias y lira ce que celle-ci n'a pas lu, sans redescendre dans le
/// document.
#[test]
fn a_clip_keeps_the_object_it_came_from() -> TestResult {
    let object = written(&track(&[clip("plan", 25, NORMAL)]))?;
    let (laid, _) = lay(&object)?;
    let first = laid.clips.first().ok_or("premier clip absent")?;
    assert_eq!(
        first.object.get("name").and_then(Value::as_str),
        Some("plan")
    );
    Ok(())
}
