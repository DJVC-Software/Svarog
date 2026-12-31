//! Les tests du format : l'instantané du projet de référence, la forme
//! canonique et l'aller-retour — ce qu'un fichier doit produire.
//!
//! Ce qu'il ne doit pas produire est à côté : `refusals` tient ce que le
//! lecteur refuse — version hors bornes, racine qui n'est pas un objet,
//! champ inconnu, règle de domaine violée —, `chain` joue le lecteur avec
//! une chaîne de migrations d'essai, `typing` tient ce que le typage depuis
//! le texte garde — clés en double refusées, fautes situées —, `fixture`
//! garde la fixture du schéma courant égale au projet de référence.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use svarog_media::generated::{Output, Recipe};
use svarog_speech::{Glossary, GlossaryEntry, LanguageTag};
use svarog_timeline::{FrameRate, MediaId, Timecode, fixtures};

use crate::domain::{ProjectMeta, ProjectSettings};
use crate::subtitles::{SubtitleMode, SubtitleStyle, SubtitleTrack};

use super::*;

mod chain;
mod fixture;
mod refusals;
mod typing;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le plus petit fichier que le lecteur accepte, clés dans le désordre,
/// sans glossaire, sans sous-titre, écrit d'un trait, au schéma courant.
///
/// Au schéma courant, et c’est ce qui compte : aucune migration n’a à
/// jouer, le texte se type tel quel, et ce que le typage depuis le texte
/// garde — clé en double refusée, faute située — se mesure dessus
/// (`typing.rs`).
const MINIMAL: &str = concat!(
    r#"{"settings":{},"media":{"entries":{}},"subtitles":{},"#,
    r#""timeline":{"ids":{"next":0},"links":[],"regions":[],"markers":[],"tracks":[],"#,
    r#""settings":{"time_base":48000,"frame_rate":"25/1","resolution":[1920,1080]}},"#,
    r#""metadata":{"name":"Vide","created_at":0,"modified_at":0,"app_version":"0.0.0"},"#,
    r#""schema_version":3}"#
);

/// Le même fichier au schéma 1 : sans `subtitles`, la clé que la
/// migration du schéma 2 pose (`migrations/subtitles.rs`). Ce qu’un
/// logiciel passé écrivait, et ce que la chaîne doit savoir relire.
const MINIMAL_V1: &str = concat!(
    r#"{"settings":{},"media":{"entries":{}},"#,
    r#""timeline":{"ids":{"next":0},"links":[],"regions":[],"markers":[],"tracks":[],"#,
    r#""settings":{"time_base":48000,"frame_rate":"25/1","resolution":[1920,1080]}},"#,
    r#""metadata":{"name":"Vide","created_at":0,"modified_at":0,"app_version":"0.0.0"},"#,
    r#""schema_version":1}"#
);

/// Une entrée d'index telle que `media` l'écrit : `clip.mp4`, 10 s,
/// vidéo 25 i/s sans son, l'empreinte du vecteur vide de BLAKE3.
const MEDIA_ENTRY: &str = concat!(
    r#"{"path":"clip.mp4","fingerprint":{"size":3,"#,
    r#""head":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""tail":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""duration":"10/1"},"info":{"container":"mov,mp4","duration":"10/1","streams":["#,
    r#"{"Video":{"codec":"h264","width":1280,"height":720,"frame_rate":"25/1","#,
    r#""pixel_format":"yuv420p","color":null}}]},"proxy":null,"imported_at":0}"#
);

/// Le projet de référence : la timeline `multitrack` de `timeline`,
/// aucun média, un glossaire d'un terme, du français vers le serbe
/// latin, deux pistes de sous-titres — une livrée à côté, une incrustée,
/// pour que la forme écrite des deux modes soit dans l'instantané —,
/// créé et écrit le 14 novembre 2023 à 22 h 13 min 20 s UTC par un
/// logiciel « 0.0.0 ».
fn reference() -> Result<Project, Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: "Référence".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    let mut project = Project::new(metadata, fixtures::multitrack()?);
    project.glossary = Some(Glossary::new(vec![GlossaryEntry {
        source: "Svarog".to_owned(),
        target: Some("Сварог".to_owned()),
        pronunciation: Some("Svarogue".to_owned()),
    }])?);
    project.settings = ProjectSettings {
        source_language: Some(LanguageTag::parse("fr")?),
        target_language: Some(LanguageTag::parse("sr-Latn")?),
    };
    project.subtitles.insert(
        LanguageTag::parse("fr")?,
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
    );
    project.subtitles.insert(
        LanguageTag::parse("sr-Latn")?,
        SubtitleTrack {
            mode: SubtitleMode::BurnIn {
                style: SubtitleStyle {
                    positions: Vec::new(),
                    font: "DejaVu Sans".to_owned(),
                    size: NonZeroU32::new(48).ok_or("taille nulle")?,
                    margin: 40,
                    preset: None,
                    karaoke: None,
                },
            },
        },
    );
    project.media.pose(project.timeline.ids_mut(), curve()?)?;
    Ok(project)
}

/// La recette d'une courbe animée, jamais générée : ce que le schéma 3
/// porte de plus (SV-512).
fn curve() -> Result<Recipe, Box<dyn StdError>> {
    let values = [
        ("color", serde_json::json!("#e4572eff")),
        ("points", serde_json::json!(12)),
        ("heading", serde_json::json!("Loyers")),
    ];
    Ok(Recipe {
        extension: "graphes".to_owned(),
        generator: "courbe".to_owned(),
        output: Output::VideoAlpha,
        values: values
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        duration: Timecode::new(6, 1)?,
        frame_rate: FrameRate::FPS_30,
        width: 1920,
        height: 1080,
    })
}

/// Message de refus du texte, ou « accepté » s'il passe.
fn refused(text: &str) -> String {
    match Project::from_json(text) {
        Ok(_) => "accepté".to_owned(),
        Err(error) => error.to_string(),
    }
}

/// La forme écrite est un contrat : un instantané qui change est un
/// changement de version du schéma, avec sa migration et sa fixture
/// (`migrations.rs`, `tests/fixtures/`), jamais une mise à jour
/// silencieuse.
#[test]
fn the_reference_project_json_is_the_snapshot() -> TestResult {
    insta::assert_snapshot!("reference_project", reference()?.to_json()?);
    Ok(())
}

#[test]
fn to_json_puts_schema_version_first_sorts_the_rest_and_ends_with_one_newline() -> TestResult {
    let json = reference()?.to_json()?;
    let head = "{\n  \"schema_version\": 3,\n  \"glossary\": {\n    \"entries\": [\n";
    assert!(json.starts_with(head), "{json}");
    assert!(json.ends_with("\n}\n") && !json.ends_with("\n\n"), "{json}");
    assert!(!json.contains('\r'), "LF seul, quel que soit l'OS");
    // La timeline s'écrit dans l'ordre de ses champs — settings, tracks,
    // markers, regions, links, ids — ; le fichier, dans celui des clés.
    let timeline = json.find("\"timeline\": {").ok_or("pas de timeline")?;
    let keys = [
        "\"ids\"",
        "\"links\"",
        "\"markers\"",
        "\"regions\"",
        "\"settings\"",
        "\"tracks\"",
    ];
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| json[timeline..].find(key).ok_or(*key))
        .collect::<Result<_, _>>()?;
    assert!(positions.is_sorted(), "{positions:?}");
    Ok(())
}

#[test]
fn from_json_reads_back_what_to_json_wrote() -> TestResult {
    let project = reference()?;
    let json = project.to_json()?;
    let read = Project::from_json(&json)?;
    assert_eq!(read.schema_version(), project.schema_version());
    assert_eq!(read.metadata, project.metadata);
    assert_eq!(read.media, project.media);
    assert_eq!(read.glossary, project.glossary);
    assert_eq!(read.subtitles, project.subtitles);
    assert_eq!(read.settings, project.settings);
    assert_eq!(read.timeline.tracks(), project.timeline.tracks());
    assert_eq!(read.to_json()?, json, "réécrit à l'identique");
    Ok(())
}

/// Ce que le lecteur exige, rien de plus : ni l'ordre des clés, ni
/// l'indentation, ni un glossaire.
#[test]
fn from_json_reads_a_minimal_hand_written_file_in_any_key_order() -> TestResult {
    let project = Project::from_json(MINIMAL)?;
    assert_eq!(project.schema_version(), 3);
    assert_eq!(project.metadata.name, "Vide");
    assert!(project.glossary.is_none());
    assert!(project.subtitles.is_empty());
    assert_eq!(project.settings, ProjectSettings::default());
    assert!(project.timeline.tracks().is_empty());
    let written = project.to_json()?;
    assert!(written.contains("\n  \"glossary\": null,\n"), "{written}");
    assert!(Project::from_json(&written)?.glossary.is_none());
    Ok(())
}

/// Une entrée d'index est sous son identifiant entier ; en clé de carte
/// il s'écrit en chaîne, se trie comme telle — « 10 » avant « 2 » — et
/// se relit en entier.
#[test]
fn media_entries_keep_their_integer_identifiers_through_the_canonical_text() -> TestResult {
    let json = MINIMAL.replacen(
        r#""media":{"entries":{}}"#,
        &format!(r#""media":{{"entries":{{"2":{MEDIA_ENTRY},"10":{MEDIA_ENTRY}}}}}"#),
        1,
    );
    assert_ne!(json, MINIMAL);
    let project = Project::from_json(&json)?;
    let ten: MediaId = serde_json::from_str("10")?;
    assert_eq!(
        project.media.entry(ten).map(|entry| entry.imported_at),
        Some(0)
    );
    let written = project.to_json()?;
    let ten_at = written.find("\n      \"10\": {\n").ok_or("pas de 10")?;
    let two_at = written.find("\n      \"2\": {\n").ok_or("pas de 2")?;
    assert!(ten_at < two_at, "{written}");
    assert_eq!(Project::from_json(&written)?.media, project.media);
    Ok(())
}
