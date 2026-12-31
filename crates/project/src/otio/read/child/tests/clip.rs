//! Un clip, à ses deux versions : ce que sa lecture donne de sa place et de sa
//! vitesse, et ce qu'elle refuse plutôt que de le deviner.

use super::*;

/// Le clip : `source_range` est en temps média — le début est un décalage
/// dans le fichier, pas une place sur la piste — et sa vitesse vient de son
/// effet.
#[test]
fn a_clip_carries_the_media_interval_it_plays_and_its_speed() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{{}},"name":"plan","source_range":{},
        "effects":[{}],"markers":[],"enabled":true}}"#,
        range(25, 50),
        warp("2.0")
    );
    let (place, dropped) = read(&json)?;
    let (source, speed) = clip(&place)?;
    assert_eq!(source.start(), Timecode::new(1, 1)?);
    assert_eq!(source.duration(), Timecode::new(2, 1)?);
    assert_eq!(speed, Ratio::new(2, 1)?);
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Sans effet, la vitesse est celle du montage par défaut : la normale.
#[test]
fn a_clip_without_an_effect_plays_at_the_normal_speed() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","source_range":{},"effects":[]}}"#,
        range(0, 25)
    );
    let (place, _) = read(&json)?;
    assert_eq!(clip(&place)?.1, Ratio::new(1, 1)?);
    Ok(())
}

/// `Clip.2` est la version que la bibliothèque de référence écrit de nos
/// `Clip.1` : mesuré. Un dispatch qui ne connaîtrait que `Clip.1` refuserait
/// tout fichier passé par `otiotool`. `Clip.3` est refusé — personne n'a dit
/// ce qu'il porte de plus.
#[test]
fn the_clip_version_the_reference_library_writes_is_read() -> TestResult {
    let json = format!(
        r#"{{"OTIO_SCHEMA":"Clip.2","source_range":{}}}"#,
        range(0, 25)
    );
    let (place, _) = read(&json)?;
    assert_eq!(clip(&place)?.0.duration(), Timecode::new(1, 1)?);
    let newer = json.replace("Clip.2", "Clip.3");
    let error = refused(&newer)?;
    assert!(
        matches!(
            error,
            Error::OtioSchemaTooNew {
                found: 3,
                supported: 2,
                ..
            }
        ),
        "{error:?}"
    );
    Ok(())
}

/// Sans `source_range`, la durée d'un enfant serait devinée, et une durée
/// devinée déplace tout ce qui suit sans le dire.
///
/// Le refus nomme sa place, son schéma et **la durée**, non le champ : un
/// `Stack.1` imbriqué sans `source_range` est la forme normale d'OTIO, et
/// « champ manquant » orienterait vers l'ajout d'un champ au fichier là où ce
/// qui manque est le calcul de sa durée (SV-332).
#[test]
fn a_child_that_declares_no_duration_is_refused() -> TestResult {
    for schema in ["Clip.1", "Gap.1", "Stack.1"] {
        let json = format!(r#"{{"OTIO_SCHEMA":"{schema}","effects":[]}}"#);
        let error = refused(&json)?;
        assert_eq!(
            error.to_string(),
            format!(
                "import OTIO : tracks.children[0].children[1] : \
                 {schema} sans « source_range » : durée inconnue"
            ),
            "{schema}"
        );
    }
    Ok(())
}
