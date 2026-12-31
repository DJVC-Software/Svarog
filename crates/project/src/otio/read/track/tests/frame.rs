//! Le cadre d'une piste : ce qu'elle garde du fichier, ce qu'elle en laisse,
//! et ce qu'elle refuse.

use super::*;

/// `enabled` est l'inverse de `muted`, et son absence laisse la piste active :
/// confondre les deux rendrait une piste muette de tout fichier étranger.
#[test]
fn a_muted_track_is_a_track_the_file_disables() -> TestResult {
    let active = written(&track(&[]))?;
    assert!(!lay(&active)?.0.muted);
    let silent = written(&track(&[]).replace(r#""enabled":true"#, r#""enabled":false"#))?;
    assert!(lay(&silent)?.0.muted);
    let absent = written(&track(&[]).replace(r#""enabled":true,"#, ""))?;
    assert!(!lay(&absent)?.0.muted);
    Ok(())
}

/// Ce qu'OTIO ne porte pas d'une piste vient de sa métadonnée : l'identifiant,
/// la nature svarog — `Text` là où `kind` dit `Video`, l'export ne distinguant
/// ni les titres ni les sous-titres — et le verrou.
#[test]
fn a_track_carries_its_svarog_identity_when_the_file_has_it() -> TestResult {
    let json = track(&[]).replace(
        r#"{"id":2,"kind":"Video","locked":false}"#,
        r#"{"id":7,"kind":"Text","locked":true}"#,
    );
    let object = written(&json)?;
    let (laid, _) = lay(&object)?;
    let meta = laid.meta.ok_or("métadonnée absente")?;
    assert_eq!(meta.id, serde_json::from_str::<TrackId>("7")?);
    assert_eq!(meta.kind, TrackKind::Text);
    assert!(meta.locked);
    assert_eq!(laid.name, "V1");
    assert_eq!(laid.otio_kind.as_deref(), Some("Video"));
    Ok(())
}

/// Un fichier qui n'est pas passé par ce logiciel n'a pas de métadonnée
/// svarog : la lecture ne l'invente pas, et ne rend que ce qu'OTIO dit.
/// Trancher appartient à l'assemblage, qui tient le générateur.
#[test]
fn a_track_without_svarog_metadata_gives_only_what_otio_says() -> TestResult {
    let json = track(&[]).replace(
        r#""metadata":{"svarog":{"id":2,"kind":"Video","locked":false}}"#,
        r#""metadata":{}"#,
    );
    let object = written(&json.replace(r#""kind":"Video"}"#, r#""kind":"Audio"}"#))?;
    let (laid, _) = lay(&object)?;
    assert!(laid.meta.is_none(), "{:?}", laid.meta);
    assert_eq!(laid.otio_kind.as_deref(), Some("Audio"));
    Ok(())
}

/// Une métadonnée svarog incomplète est un refus : la lire au mieux rendrait
/// une piste dont l'identifiant ou la nature seraient inventés.
#[test]
fn an_incomplete_svarog_metadata_is_refused() -> TestResult {
    let json = track(&[]).replace(r#","kind":"Video","locked":false}}"#, "}}");
    let object = written(&json)?;
    let error = refused(&object)?;
    assert!(
        matches!(&error, Error::OtioField { at, .. } if at == "tracks.children[0].metadata.svarog"),
        "{error:?}"
    );
    Ok(())
}

/// Ce qui rogne ou étire la piste entière, et ce qui l'annote, est nommé : le
/// montage ne porte de vitesse que par clip, et n'annote que la timeline.
#[test]
fn what_a_track_trims_stretches_or_annotates_is_named() -> TestResult {
    let json = track(&[])
        .replace(
            r#""source_range":null"#,
            &format!(r#""source_range":{}"#, range(0, 25)),
        )
        .replace(
            r#""effects":[]"#,
            r#""effects":[{"OTIO_SCHEMA":"LinearTimeWarp.1"}]"#,
        )
        .replace(
            r#""markers":[]"#,
            r#""markers":[{"OTIO_SCHEMA":"Marker.2","name":"repère"}]"#,
        );
    let object = written(&json)?;
    let (_, dropped) = lay(&object)?;
    assert_eq!(
        dropped,
        vec![
            Dropped::field(AT, "source_range"),
            Dropped::field(AT, "effects"),
            Dropped::field(AT, "markers"),
        ]
    );
    Ok(())
}

/// Un objet qui n'est pas une piste est refusé là où une piste est attendue :
/// le lire au mieux monterait une piste autour d'un clip. L'ancien nom d'une
/// piste, lui, en est une.
#[test]
fn an_object_that_is_not_a_track_is_refused() -> TestResult {
    let plan = written(&clip("plan", 25, NORMAL))?;
    assert_eq!(
        refused(&plan)?.to_string(),
        "import OTIO : tracks.children[0] : « Clip.1 » n'est pas une piste"
    );
    let old = written(&track(&[]).replace("Track.1", "Sequence.1"))?;
    assert_eq!(lay(&old)?.0.name, "V1");
    Ok(())
}

/// Une piste d'une version plus récente est refusée : la lire comme la version
/// connue en perdrait une part sans le dire.
#[test]
fn a_track_of_a_newer_schema_is_refused() -> TestResult {
    let object = written(&track(&[]).replace("Track.1", "Track.2"))?;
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

/// Un `children` qui n'est pas une liste est un refus : une piste sans enfants
/// est vide, une piste dont les enfants ne sont pas une suite n'est pas une
/// piste.
#[test]
fn children_that_are_not_a_list_are_refused() -> TestResult {
    let object = written(&track(&[]).replace(r#""children":[]"#, r#""children":{}"#))?;
    assert_eq!(
        refused(&object)?.to_string(),
        "import OTIO : tracks.children[0] : champ « children » n'est pas une liste"
    );
    Ok(())
}
