//! Ce qu'un clip joue : `media_reference` de `Clip.1`, la carte
//! `media_references` de `Clip.2`, et la clé active qui tranche.

use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document, celui du premier clip de la première piste.
const AT: &str = "tracks.children[0].children[0]";

/// Le clip que joue l'épreuve : une URL par média, pour que la référence
/// retenue se distingue de celle qui est laissée.
fn external(name: &str) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"ExternalReference.1","metadata":{{}},"name":"{name}",
        "available_range":null,"target_url":"file:///C:/m/{name}.mp4"}}"#
    )
}

/// Ce que joue le clip qu'écrit ce texte, et ce qu'il laisse.
fn played(json: &str) -> Result<Played, Box<dyn StdError>> {
    Ok(serde_json::from_str(json)?)
}

/// L'URL du fichier joué.
fn url<'a>(source: &Source<'a>) -> Result<&'a str, Box<dyn StdError>> {
    match source {
        Source::File { url, .. } => Ok(url),
        other => Err(format!("{other:?} au lieu d'un fichier").into()),
    }
}

/// La forme de notre export : un seul champ, et c'est lui qui est joué.
#[test]
fn a_clip_that_carries_one_reference_plays_it() -> TestResult {
    let json = format!(r#"{{"media_reference":{}}}"#, external("plan"));
    let played = played(&json)?;
    let mut dropped = Vec::new();
    let source = played.source(AT, &mut dropped)?;
    assert_eq!(url(&source)?, "file:///C:/m/plan.mp4");
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// La forme de la bibliothèque de référence : la carte, et la clé qui dit
/// laquelle. La seconde entrée est forgée — les fichiers mesurés n'en
/// portent qu'une — et c'est elle qui fait tomber une lecture qui prendrait
/// la première clé de la carte : `ALTERNATE` précède `DEFAULT_MEDIA`.
#[test]
fn a_clip_plays_the_reference_its_active_key_names() -> TestResult {
    let json = format!(
        r#"{{"media_references":{{"ALTERNATE":{},"DEFAULT_MEDIA":{}}},
        "active_media_reference_key":"DEFAULT_MEDIA"}}"#,
        external("autre"),
        external("plan")
    );
    let played = played(&json)?;
    let mut dropped = Vec::new();
    let source = played.source(AT, &mut dropped)?;
    assert_eq!(url(&source)?, "file:///C:/m/plan.mp4");
    assert_eq!(
        dropped,
        vec![Dropped::reference(
            "tracks.children[0].children[0].media_references[ALTERNATE]",
            "ExternalReference.1"
        )]
    );
    Ok(())
}

/// Sans clé active, celle du format : `DEFAULT_MEDIA`. La carte porte une
/// autre entrée pour que « prendre la seule » ne suffise pas à passer.
#[test]
fn a_map_without_an_active_key_plays_the_key_otio_writes() -> TestResult {
    let json = format!(
        r#"{{"media_references":{{"ALTERNATE":{},"DEFAULT_MEDIA":{}}}}}"#,
        external("autre"),
        external("plan")
    );
    let played = played(&json)?;
    let mut dropped = Vec::new();
    let source = played.source(AT, &mut dropped)?;
    assert_eq!(url(&source)?, "file:///C:/m/plan.mp4");
    assert_eq!(dropped.len(), 1, "{dropped:?}");
    Ok(())
}

/// Quand le clip porte les deux formes, la carte gouverne : seul un
/// logiciel qui l'écrit peut écrire les deux.
#[test]
fn when_a_clip_carries_both_forms_the_map_governs() -> TestResult {
    let json = format!(
        r#"{{"media_reference":{},"media_references":{{"DEFAULT_MEDIA":{}}},
        "active_media_reference_key":"DEFAULT_MEDIA"}}"#,
        external("champ"),
        external("carte")
    );
    let played = played(&json)?;
    let mut dropped = Vec::new();
    let source = played.source(AT, &mut dropped)?;
    assert_eq!(url(&source)?, "file:///C:/m/carte.mp4");
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// Une clé active qu'aucune entrée ne porte est un refus : jouer une autre
/// entrée jouerait un média que personne n'a désigné.
#[test]
fn an_active_key_that_names_no_entry_is_refused() -> TestResult {
    let json = format!(
        r#"{{"media_references":{{"DEFAULT_MEDIA":{}}},
        "active_media_reference_key":"PROXY"}}"#,
        external("plan")
    );
    let played = played(&json)?;
    let mut dropped = Vec::new();
    let error = played.source(AT, &mut dropped).err().ok_or("accepté")?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.children[0].children[0] : \
         « active_media_reference_key » nomme « PROXY », absente de la carte"
    );
    Ok(())
}

/// Un clip sans aucune des deux formes ne nomme aucun média, et ce n'est
/// pas un refus : rien n'a été perdu, rien n'est deviné.
#[test]
fn a_clip_that_carries_no_reference_plays_nothing() -> TestResult {
    let played = played(r#"{"name":"plan"}"#)?;
    let mut dropped = Vec::new();
    let source = played.source(AT, &mut dropped)?;
    assert!(matches!(source, Source::Nothing), "{source:?}");
    assert_eq!(dropped, Vec::new());
    Ok(())
}
