//! La pile des pistes : ce qu'elle rend, dans quel ordre, et ce qu'elle
//! laisse.
//!
//! Tous les attendus sont recopiés à la main.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document : la pile est le champ `tracks` de la timeline.
const AT: &str = "tracks";

/// Une piste vide nommée `name`, de schéma `schema`.
fn track(schema: &str, name: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"{schema}",
        "metadata":{{"svarog":{{"id":2,"kind":"Video","locked":false}}}},
        "name":"{name}","source_range":null,"effects":[],"markers":[],"enabled":true,
        "children":[],"kind":"Video"}}"#
    )
}

/// La pile qu'écrit l'export, ses enfants donnés.
fn stack(children: &[String]) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Stack.1","metadata":{{}},"name":"tracks","source_range":null,
        "effects":[],"markers":[],"enabled":true,"children":[{}]}}"#,
        children.join(",")
    )
}

/// L'objet de la pile qu'écrit ce texte.
fn written(json: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(json)?)
}

/// Les pistes de la pile, et ce qu'elle laisse.
fn read(object: &Value) -> Result<(Vec<Laid<'_>>, Vec<Dropped>), Box<dyn StdError>> {
    let mut dropped = Vec::new();
    let tracks = Stack::read(object, AT)?.tracks(AT, &mut dropped)?;
    Ok((tracks, dropped))
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(object: &Value) -> Result<Error, Box<dyn StdError>> {
    let mut dropped = Vec::new();
    match Stack::read(object, AT).and_then(|stack| stack.tracks(AT, &mut dropped).map(|_| ())) {
        Ok(()) => Err("accepté".into()),
        Err(error) => Ok(error),
    }
}

/// Les noms des pistes, dans l'ordre où elles sortent.
fn names<'a>(tracks: &'a [Laid<'_>]) -> Vec<&'a str> {
    tracks.iter().map(|track| track.name.as_str()).collect()
}

/// Les pistes sortent dans l'ordre d'empilement du fichier : la première au
/// fond, comme OTIO compose et comme l'export écrit. Les trier ou les
/// renverser changerait quelle piste en couvre une autre.
#[test]
fn a_stack_gives_its_tracks_in_the_order_they_are_stacked() -> TestResult {
    let children = [
        track("Track.1", "V1"),
        track("Track.1", "V2"),
        track("Track.1", "A1"),
    ];
    let object = written(&stack(&children))?;
    let (tracks, dropped) = read(&object)?;
    assert_eq!(names(&tracks), vec!["V1", "V2", "A1"]);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// L'ancien nom d'une piste en est une : un fichier d'avant le renommage n'a
/// pas à voir sa piste laissée.
#[test]
fn the_old_name_of_a_track_reads_as_a_track() -> TestResult {
    let object = written(&stack(&[track("Sequence.1", "V1")]))?;
    let (tracks, dropped) = read(&object)?;
    assert_eq!(names(&tracks), vec!["V1"]);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Un enfant qui n'est pas une piste est nommé et laissé, sans refus : les
/// pistes d'une pile sont parallèles, et en perdre une n'en déplace aucune
/// autre — c'est l'inverse de la règle d'une piste, où ce qui n'est pas porté
/// tient la place qu'il déclare. Les pistes qui suivent gardent leur rang.
#[test]
fn a_stack_child_that_is_not_a_track_is_named_and_left() -> TestResult {
    let children = [
        track("Track.1", "V1"),
        r#"{"OTIO_SCHEMA":"Clip.1","name":"plan"}"#.to_owned(),
        track("Track.1", "V2"),
    ];
    let object = written(&stack(&children))?;
    let (tracks, dropped) = read(&object)?;
    assert_eq!(names(&tracks), vec!["V1", "V2"]);
    assert_eq!(dropped, vec![Dropped::item("tracks.children[1]", "Clip.1")]);
    Ok(())
}

/// Ce qui rogne ou étire le montage entier est nommé : le montage ne porte ni
/// l'un ni l'autre. Les marqueurs de la pile, eux, sont ceux de la timeline et
/// ne sont pas touchés ici.
#[test]
fn what_a_stack_trims_or_stretches_is_named() -> TestResult {
    let json = stack(&[])
        .replace(
            r#""source_range":null"#,
            r#""source_range":{"OTIO_SCHEMA":"TimeRange.1"}"#,
        )
        .replace(
            r#""effects":[]"#,
            r#""effects":[{"OTIO_SCHEMA":"FreezeFrame.1"}]"#,
        )
        .replace(
            r#""markers":[]"#,
            r#""markers":[{"OTIO_SCHEMA":"Marker.2","name":"repère"}]"#,
        );
    let object = written(&json)?;
    let (tracks, dropped) = read(&object)?;
    assert!(tracks.is_empty(), "{:?}", names(&tracks));
    assert_eq!(
        dropped,
        vec![
            Dropped::field("tracks", "source_range"),
            Dropped::field("tracks", "effects"),
        ]
    );
    Ok(())
}

/// Les marqueurs de la pile sont ceux de la timeline : c'est elle qui les
/// porte, toutes pistes confondues, et c'est de la pile que l'assemblage les
/// prend. Les lire ailleurs — sur un clip, sur une piste — ne les rendrait pas.
#[test]
fn the_markers_of_a_stack_are_those_of_the_timeline() -> TestResult {
    let json = stack(&[]).replace(
        r#""markers":[]"#,
        r#""markers":[{"OTIO_SCHEMA":"Marker.2","metadata":{},"name":"repère",
        "color":"RED","marked_range":{"OTIO_SCHEMA":"TimeRange.1",
        "start_time":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":25},
        "duration":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":0}},
        "comment":""}]"#,
    );
    let object = written(&json)?;
    let mut dropped = Vec::new();
    let markers = Stack::read(&object, AT)?.markers(AT, &mut dropped)?;
    let labels: Vec<&str> = markers.iter().map(|marker| marker.label.as_str()).collect();
    assert_eq!(labels, ["repère"]);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Un objet qui n'est pas une pile est refusé là où la pile des pistes est
/// attendue : monter une pile autour d'une piste rendrait un montage que
/// personne n'a monté.
#[test]
fn an_object_that_is_not_a_stack_is_refused() -> TestResult {
    let object = written(&track("Track.1", "V1"))?;
    assert_eq!(
        refused(&object)?.to_string(),
        "import OTIO : tracks : « Track.1 » n'est pas une pile de pistes"
    );
    Ok(())
}

/// Une pile d'une version plus récente est refusée : la lire comme la version
/// connue en perdrait une part sans le dire.
#[test]
fn a_stack_of_a_newer_schema_is_refused() -> TestResult {
    let object = written(&stack(&[]).replace("Stack.1", "Stack.2"))?;
    let error = refused(&object)?;
    assert!(
        matches!(
            error,
            Error::OtioSchemaTooNew {
                found: 2,
                supported: 1,
                ..
            }
        ),
        "{error:?}"
    );
    Ok(())
}

/// Un enfant qui ne déclare pas son schéma est refusé : sans schéma, rien ne
/// dit si c'est une piste, et le nommer dans le rapport demande de l'avoir.
#[test]
fn a_child_without_a_schema_is_refused() -> TestResult {
    let object = written(&stack(&[r#"{"name":"mystère"}"#.to_owned()]))?;
    assert_eq!(
        refused(&object)?.to_string(),
        "import OTIO : tracks.children[0] : champ « OTIO_SCHEMA » manquant"
    );
    Ok(())
}
