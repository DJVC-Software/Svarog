//! Les trois schémas de référence, lus sur les textes que les fichiers
//! portent.
//!
//! Chaque texte est recopié d'un fichier relevé — notre export, ou sa
//! réécriture par `otiotool` — et chaque attendu est écrit à la main : une
//! URL, une durée, un nom de générateur. Aucun ne vient de la lecture
//! éprouvée.

use std::error::Error as StdError;

use svarog_timeline::Timecode;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document, celui d'un clip de la première piste.
const AT: &str = "tracks.children[0].children[0].media_reference";

/// Les **trois** clips-média de `fixtures::multitrack()`, tels que notre export
/// les écrit — recopié de `otio/snapshots/…multitrack.snap` : aucun média dans
/// l'index, `available_range` nul. Ses deux calques texte portent l'autre
/// schéma, [`GENERATOR`].
const MISSING: &str = r#"{"OTIO_SCHEMA":"MissingReference.1","metadata":{},
    "name":"","available_range":null}"#;

/// La même référence après `otiotool --input … --output tiers.otio`,
/// relevée sur le fichier produit : le cadre d'image en plus, à `null`.
const MISSING_REWRITTEN: &str = r#"{"OTIO_SCHEMA":"MissingReference.1","metadata":{},
    "name":"","available_range":null,"available_image_bounds":null}"#;

/// Un média de l'index : l'URL `file://` et les 5 s que la sonde a
/// mesurées, sur la grille à 25 i/s.
const EXTERNAL: &str = r#"{"OTIO_SCHEMA":"ExternalReference.1","metadata":{},
    "name":"plan","available_range":{"OTIO_SCHEMA":"TimeRange.1",
    "start_time":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":0},
    "duration":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":125}},
    "target_url":"file:///C:/m/plan.mp4"}"#;

/// Le générateur d'un calque texte, en deux moitiés dont chacune a sa source :
/// les cinq champs que notre export écrit, recopiés de
/// `otio/snapshots/…multitrack.snap`, plus l'`available_image_bounds` à `null`
/// que la bibliothèque de référence ajoute à **toute** référence (obstacle 4).
/// Aucun fichier du dépôt ne porte cette forme entière : le fichier tiers de
/// `tests/otio_tiers.rs` est écrit dans un dossier temporaire et supprimé.
const GENERATOR: &str = r#"{"OTIO_SCHEMA":"GeneratorReference.1","metadata":{},
    "name":"Titre","available_range":null,"available_image_bounds":null,
    "generator_kind":"svarog.text","parameters":{}}"#;

/// La référence qu'écrit ce texte.
fn reference(json: &str) -> Result<Reference, Box<dyn StdError>> {
    Ok(serde_json::from_str(json)?)
}

/// Le refus, pour les textes qui n'en portent pas un.
fn refused(json: &str) -> Result<Error, Box<dyn StdError>> {
    let reference = reference(json)?;
    let mut dropped = Vec::new();
    match reference.source(AT, &mut dropped) {
        Ok(source) => Err(format!("{source:?} accepté").into()),
        Err(error) => Ok(error),
    }
}

/// Les trois schémas de notre export se lisent, et un `available_range`
/// nul n'est ni une perte ni un refus : c'est ce que les cinq `Clip.1` de la
/// fixture du critère portent, les trois clips-média comme les deux calques.
#[test]
fn the_three_reference_schemas_of_our_export_read_back() -> TestResult {
    let mut dropped = Vec::new();
    for json in [MISSING, MISSING_REWRITTEN] {
        let reference = reference(json)?;
        let source = reference.source(AT, &mut dropped)?;
        assert!(matches!(source, Source::Nothing), "{source:?}");
    }
    let external = reference(EXTERNAL)?;
    let source = external.source(AT, &mut dropped)?;
    match source {
        Source::File { url, .. } => assert_eq!(url, "file:///C:/m/plan.mp4"),
        other => return Err(format!("{other:?} au lieu d'un fichier").into()),
    }
    let generator = reference(GENERATOR)?;
    let source = generator.source(AT, &mut dropped)?;
    match source {
        Source::Generator { kind } => assert_eq!(kind, "svarog.text"),
        other => return Err(format!("{other:?} au lieu d'un générateur").into()),
    }
    assert_eq!(dropped, Vec::new());
    Ok(())
}

/// L'étendue du média revient entière : 5 s à partir de zéro, recopiées à
/// la main — 125 trames à 25 i/s. Le début et la durée ne s'échangent pas.
#[test]
fn an_external_reference_keeps_the_range_the_media_declares() -> TestResult {
    let external = reference(EXTERNAL)?;
    let mut dropped = Vec::new();
    let source = external.source(AT, &mut dropped)?;
    match source {
        Source::File {
            available: Some(range),
            ..
        } => {
            let place = format!("{AT}.available_range");
            assert_eq!(range.start(&place)?, Timecode::new(0, 1)?);
            assert_eq!(range.duration(&place)?, Timecode::new(5, 1)?);
        }
        other => return Err(format!("{other:?} sans étendue").into()),
    }
    Ok(())
}

/// Ce que la bibliothèque de référence ajoute est nommé quand il porte
/// quelque chose, et tu par `null` : sans cette distinction, tout fichier
/// passé par elle rendrait une perte par référence.
#[test]
fn what_a_reference_carries_and_the_domain_does_not_is_named() -> TestResult {
    let bounds = r#"{"OTIO_SCHEMA":"ExternalReference.1","target_url":"file:///C:/m/a.mp4",
        "available_image_bounds":{"OTIO_SCHEMA":"Box2d.1"}}"#;
    let mut dropped = Vec::new();
    reference(bounds)?.source(AT, &mut dropped)?;
    let parameters = r#"{"OTIO_SCHEMA":"GeneratorReference.1","generator_kind":"SolidColor",
        "parameters":{"color":"red"}}"#;
    reference(parameters)?.source(AT, &mut dropped)?;
    let names: Vec<String> = dropped.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        vec![
            format!("{AT} : champ « available_image_bounds » non porté"),
            format!("{AT} : champ « parameters » non porté"),
        ]
    );
    Ok(())
}

/// Un schéma de référence que cette lecture ne connaît pas est nommé, et
/// le clip se lit sans média : ni refus du fichier entier, ni média
/// inventé. Sa version ne lui est pas opposée — `.9` passe comme `.1`,
/// puisque aucune version de ce nom-là n'est lue.
#[test]
fn a_reference_schema_this_reading_does_not_know_is_named() -> TestResult {
    let unknown = r#"{"OTIO_SCHEMA":"ImageSequenceReference.1","target_url_base":"file:///C:/m/"}"#;
    let mut dropped = Vec::new();
    let reference = reference(unknown)?;
    let source = reference.source(AT, &mut dropped)?;
    assert!(matches!(source, Source::Nothing), "{source:?}");
    assert_eq!(
        dropped,
        vec![Dropped::reference(AT, "ImageSequenceReference.1")]
    );
    Ok(())
}

/// Un champ dont la lecture d'un schéma dépend est refusé absent, jamais
/// remplacé : une URL vide désignerait un fichier, un générateur sans nom
/// passerait pour un calque de ce logiciel.
#[test]
fn a_reference_without_the_field_its_schema_needs_is_refused() -> TestResult {
    let no_url = r#"{"OTIO_SCHEMA":"ExternalReference.1","name":"plan"}"#;
    let error = refused(no_url)?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    assert_eq!(
        error.to_string(),
        "import OTIO : tracks.children[0].children[0].media_reference : \
         champ « target_url » manquant"
    );
    let no_kind = r#"{"OTIO_SCHEMA":"GeneratorReference.1","name":"Titre"}"#;
    let error = refused(no_kind)?;
    assert!(matches!(error, Error::OtioField { .. }), "{error:?}");
    Ok(())
}

/// Une référence d'une version plus récente que celle qui est lue est
/// refusée, objet par objet : ses champs ne sont pas ceux d'ici.
#[test]
fn a_reference_from_the_future_is_refused() -> TestResult {
    let error = refused(r#"{"OTIO_SCHEMA":"ExternalReference.2","target_url":"file:///a"}"#)?;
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
