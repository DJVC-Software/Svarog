//! Les enfants d'une piste : les trous et ce que le montage ne porte pas ici,
//! le clip et la transition dans leur propre module.
//!
//! Tous les attendus sont recopiés à la main : aucun ne vient d'une fonction de
//! ce module, ni d'une constante que la lecture lit.

use std::error::Error as StdError;

use super::*;

mod clip;
mod transition;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document : le deuxième enfant de la première piste.
const AT: &str = "tracks.children[0].children[1]";

/// Un `RationalTime.1` de `count` images à 25 par seconde, comme les fichiers
/// l'écrivent — `OTIO_SCHEMA` compris, que la lecture du temps ne lit pas.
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

/// Un `LinearTimeWarp.1` de vitesse `scalar`, tel que l'export l'écrit : le
/// seul flottant qu'un fichier de ce logiciel porte.
fn warp(scalar: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"LinearTimeWarp.1","metadata":{{}},"name":"",
        "effect_name":"","time_scalar":{scalar}}}"#
    )
}

/// La place que prend l'objet qu'écrit ce texte, et ce qu'il laisse.
fn read(json: &str) -> Result<(Place, Vec<Dropped>), Box<dyn StdError>> {
    let object: Value = serde_json::from_str(json)?;
    let mut dropped = Vec::new();
    let place = place(&object, AT, &mut dropped)?;
    Ok((place, dropped))
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(json: &str) -> Result<Error, Box<dyn StdError>> {
    let object: Value = serde_json::from_str(json)?;
    let mut dropped = Vec::new();
    match place(&object, AT, &mut dropped) {
        Ok(place) => Err(format!("{place:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// La durée d'un trou.
fn gap(place: &Place) -> Result<Timecode, Box<dyn StdError>> {
    match place {
        Place::Gap { duration } => Ok(*duration),
        other => Err(format!("{other:?} au lieu d'un trou").into()),
    }
}

/// La durée tenue par ce que le montage ne porte pas.
fn held(place: &Place) -> Result<Timecode, Box<dyn StdError>> {
    match place {
        Place::Held { duration } => Ok(*duration),
        other => Err(format!("{other:?} au lieu d'une place tenue").into()),
    }
}

/// L'emprise et la vitesse d'un clip.
fn clip(place: &Place) -> Result<(svarog_timeline::TimeRange, Ratio), Box<dyn StdError>> {
    match place {
        Place::Clip { source, speed } => Ok((*source, *speed)),
        other => Err(format!("{other:?} au lieu d'un clip").into()),
    }
}

/// Le fondu.
fn fade(place: &Place) -> Result<Transition, Box<dyn StdError>> {
    match place {
        Place::Transition(transition) => Ok(transition.clone()),
        other => Err(format!("{other:?} au lieu d'une transition").into()),
    }
}

/// Un trou tel que notre export l'écrit : `start_time` y est le curseur absolu
/// de la timeline, relevé dans cette exécution à `75/25` sur le trou de queue de
/// la seconde piste du montage riche (`tests/round_trip/rich.rs`). Seule la
/// durée est lue — prendre le début rendrait 2 s au lieu de 1 s ici, et zéro
/// sur le même trou écrit par la bibliothèque de référence.
#[test]
fn a_gap_gives_the_duration_it_declares_not_its_start() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Gap.1","metadata":{{}},"name":"","source_range":{},
        "effects":[],"markers":[],"enabled":true}}"#,
        range(50, 25)
    );
    let (place, dropped) = read(&json)?;
    assert_eq!(gap(&place)?, Timecode::new(1, 1)?);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// L'ancien nom d'un trou se lit comme le nouveau : un fichier d'avant le
/// renommage n'a pas à passer pour un schéma inconnu.
#[test]
fn the_old_name_of_a_gap_reads_as_a_gap() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Filler.1","source_range":{}}}"#,
        range(0, 50)
    );
    let (place, _) = read(&json)?;
    assert_eq!(gap(&place)?, Timecode::new(2, 1)?);
    Ok(())
}

/// Une durée nulle ou négative est refusée par le domaine : la première
/// laisserait un trou qui n'en est pas un, la seconde ferait reculer le
/// curseur de la piste et ferait chevaucher deux clips loin de sa cause.
#[test]
fn a_gap_whose_duration_is_not_positive_is_refused() -> TestResult {
    for duration in [0, -25] {
        let json = format!(
            r#"{{"OTIO_SCHEMA":"Gap.1","source_range":{}}}"#,
            range(0, duration)
        );
        let error = refused(&json)?;
        assert!(
            matches!(error, Error::OtioImportTime { .. }),
            "{duration} : {error:?}"
        );
    }
    Ok(())
}

/// Une pile imbriquée dans une piste n'est pas portée par le montage, qui n'a
/// pas de composition dans une composition. Elle tient **exactement** la
/// durée qu'elle déclare : la sauter placerait tout ce qui suit deux secondes
/// trop tôt, et l'aplatir monterait un montage que personne n'a monté
/// (SV-332).
#[test]
fn a_nested_composition_holds_the_place_it_declares() -> TestResult {
    for schema in ["Stack.1", "Track.1", "Sequence.1"] {
        let json = format!(
            r#"{{"OTIO_SCHEMA":"{schema}","source_range":{},"children":[]}}"#,
            range(0, 50)
        );
        let (place, dropped) = read(&json)?;
        assert_eq!(held(&place)?, Timecode::new(2, 1)?, "{schema}");
        assert_eq!(
            dropped,
            vec![Dropped::item("tracks.children[0].children[1]", schema)],
            "{schema}"
        );
    }
    Ok(())
}

/// Un schéma que cette lecture ne connaît pas suit la même règle : nommé, et
/// tenant sa place. Aucun plafond de version ne lui est opposé — sa version
/// ne veut rien dire pour nous.
#[test]
fn a_schema_this_reading_does_not_know_holds_its_place() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"studio.Nested.7","source_range":{}}}"#,
        range(0, 25)
    );
    let (place, dropped) = read(&json)?;
    assert_eq!(held(&place)?, Timecode::new(1, 1)?);
    assert_eq!(
        dropped,
        vec![Dropped::item(
            "tracks.children[0].children[1]",
            "studio.Nested.7"
        )]
    );
    Ok(())
}

/// Un effet posé sur un trou n'est pas une vitesse : un trou ne joue rien.
/// Il est nommé là où il est, et la durée du trou ne change pas.
#[test]
fn an_effect_on_a_gap_is_named_not_taken_for_a_speed() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Gap.1","source_range":{},"effects":[{}]}}"#,
        range(0, 25),
        warp("2.0")
    );
    let (place, dropped) = read(&json)?;
    assert_eq!(gap(&place)?, Timecode::new(1, 1)?);
    assert_eq!(
        dropped,
        vec![Dropped::effect(
            "tracks.children[0].children[1].effects[0]",
            "LinearTimeWarp.1"
        )]
    );
    Ok(())
}

/// Le montage annote la timeline, pas ses items : un marqueur posé sur un
/// clip est nommé. Notre export écrit `"markers": []`, qui n'est pas une
/// perte (`dropped.rs`) — sans quoi l'aller-retour de nos propres fichiers
/// rendrait une entrée par item.
#[test]
fn a_marker_on_an_item_is_named() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","source_range":{},
        "markers":[{{"OTIO_SCHEMA":"Marker.2","name":"repère"}}]}}"#,
        range(0, 25)
    );
    let (_, dropped) = read(&json)?;
    assert_eq!(
        dropped,
        vec![Dropped::field("tracks.children[0].children[1]", "markers")]
    );
    Ok(())
}
