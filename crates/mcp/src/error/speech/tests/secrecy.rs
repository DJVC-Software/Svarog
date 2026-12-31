//! Ce qui ne sort pas d'un refus de parole : un texte libre dans
//! `details` — le seul chemin par lequel une clé mal masquée sortirait —,
//! et un chemin du serveur, où que ce soit.
//!
//! Les exemplaires de `fixtures::errors` n'en portent aucun : ils ne
//! prouveraient rien. Ceux d'ici portent un marqueur dans chaque champ
//! libre, et le refus sérialisé ne doit pas le contenir.

use serde_json::{Value, json};
use svarog_speech::ModelSize;

use super::*;

/// Ce qu'un adaptateur aurait laissé passer : une clé dans le texte que
/// le réseau ou le service répètent.
const LEAKED: &str = "sk-cle-factice-0042";

/// Un répertoire du serveur, hors racines : le cache ou le magasin de
/// modèles.
const SERVER_DIR: &str = "svarog-cache-du-serveur";

/// Une variante par champ de texte libre, le marqueur dedans.
fn carrying_free_text() -> Vec<Error> {
    let text = || format!("réponse : {LEAKED}");
    vec![
        Error::InvalidLanguageTag { text: text() },
        Error::SubtitleSyntax {
            line: 1,
            reason: text(),
        },
        Error::NotSerbian { language: text() },
        Error::DuplicateGlossaryEntry { term: text() },
        Error::Unreachable {
            provider: Provider::GoogleTts,
            detail: text(),
        },
        Error::ServiceRefused {
            provider: Provider::ElevenLabs,
            status: 401,
            detail: text(),
        },
        Error::UnexpectedResponse {
            provider: Provider::ElevenLabs,
            detail: text(),
        },
        Error::RedirectRefused { host: text() },
        Error::ModelDownloadFailed {
            size: ModelSize::Small,
            detail: text(),
        },
        Error::ChecksumMismatch {
            size: ModelSize::Small,
            expected: text(),
            found: text(),
        },
        Error::WordUnplaced {
            text: text(),
            detail: text(),
        },
    ]
}

/// Les sept variantes qui nomment un fichier du serveur.
fn carrying_a_server_path() -> Vec<Error> {
    let path = || std::env::temp_dir().join(SERVER_DIR).join("0001.mp3");
    let detail = || "accès refusé".to_owned();
    vec![
        Error::OutputUnwritable {
            path: path(),
            detail: detail(),
        },
        Error::ModelMissing {
            size: ModelSize::Base,
            path: path(),
        },
        Error::ModelRejected {
            size: ModelSize::Base,
            path: path(),
            expected: "aa".to_owned(),
            found: "bb".to_owned(),
        },
        Error::ModelUnreadable {
            path: path(),
            detail: detail(),
        },
        Error::AudioUnreadable {
            path: path(),
            detail: detail(),
        },
        Error::TranscriptionFailed {
            path: path(),
            detail: detail(),
        },
        Error::FitFailed {
            path: path(),
            detail: detail(),
        },
    ]
}

#[test]
fn no_free_text_field_reaches_the_details() {
    for error in carrying_free_text() {
        let refusal = ToolError::from(error);
        let details = json!(refusal.details).to_string();
        assert!(
            !details.contains(LEAKED),
            "« {} » : {details}",
            refusal.code
        );
    }
}

/// Le message, lui, garde le texte libre : c'est ce que le domaine dit, et
/// l'adaptateur en a déjà retiré la clé. Sans ce témoin, le test précédent
/// passerait aussi sur des exemplaires où le marqueur n'est nulle part.
#[test]
fn the_marker_is_really_carried_by_the_samples() {
    for error in carrying_free_text() {
        let refusal = ToolError::from(error);
        assert!(refusal.message.contains(LEAKED), "« {} »", refusal.code);
    }
}

#[test]
fn no_server_path_reaches_a_refusal() {
    for error in carrying_a_server_path() {
        // Le domaine, lui, nomme le chemin : sinon le test ne prouverait
        // rien.
        assert!(error.to_string().contains(SERVER_DIR), "{error}");
        let refusal = json!(ToolError::from(error)).to_string();
        assert!(!refusal.contains(SERVER_DIR), "{refusal}");
    }
}

/// Ce que `details` porte est ce que l'ADR 0007 y admet : un nombre,
/// `null`, ou l'un des mots de [`WORDS`]. Aucun chemin, aucun message,
/// aucune forme de `Debug`, aucune clé.
#[test]
fn details_carry_only_admitted_shapes() -> TestResult {
    for error in fixtures::errors()? {
        let refusal = ToolError::from(error);
        let Some(details) = refusal.details else {
            continue;
        };
        let fields = details
            .as_object()
            .ok_or_else(|| format!("« {} » : hors objet : {details}", refusal.code))?;
        for (field, value) in fields {
            assert!(admitted(value), "« {} » : {field} = {value}", refusal.code);
        }
    }
    Ok(())
}

fn admitted(value: &Value) -> bool {
    match value {
        Value::Null | Value::Number(_) => true,
        Value::String(text) => WORDS.contains(&text.as_str()),
        Value::Bool(_) | Value::Array(_) | Value::Object(_) => false,
    }
}

/// Les seules chaînes que `details` porte, écrites à la main : les quatre
/// noms publiés d'un moteur, les trois champs d'une entrée de glossaire, et
/// les deux variables où une clé s'attend. Une forme ne suffirait pas : une
/// clé `ElevenLabs` est faite de minuscules, de chiffres et d'un `_`, et
/// passerait pour un mot en `snake_case`. Une valeur nouvelle s'ajoute ici,
/// en le sachant.
const WORDS: [&str; 9] = [
    "eleven_labs",
    "google_tts",
    "piper",
    "other",
    "source",
    "target",
    "pronunciation",
    "ELEVENLABS_API_KEY",
    "GOOGLE_TTS_API_KEY",
];

/// Une clé factice à la forme de celles d'`ElevenLabs` : `sk_`, puis
/// quarante-huit chiffres hexadécimaux en minuscules.
fn elevenlabs_shaped() -> String {
    format!("sk_{}", "0123456789abcdef".repeat(3))
}

/// Le garde-fou lui-même, sur ce qu'il doit laisser passer et sur ce qu'il
/// doit arrêter. Un audit qui n'attrape rien n'audite rien.
#[test]
fn the_guard_refuses_a_path_a_message_and_a_key() {
    assert!(admitted(&json!(5_000)));
    assert!(admitted(&json!(null)));
    assert!(admitted(&json!("eleven_labs")));
    assert!(admitted(&json!("ELEVENLABS_API_KEY")));
    assert!(!admitted(&json!("")));
    assert!(!admitted(&json!("synth/0001.mp3")));
    assert!(!admitted(&json!("voix inconnue")));
    assert!(!admitted(&json!(LEAKED)));
    assert!(!admitted(&json!("ElevenLabs")));
    assert!(!admitted(&json!(true)));
    assert!(!admitted(&json!(["eleven_labs"])));
    // L'oracle : la forme seule l'admettait.
    assert!(is_snake_case(&elevenlabs_shaped()));
    assert!(!admitted(&json!(elevenlabs_shaped())));
    assert!(!admitted(&json!("AIzaSyD-factice_0123456789abcdefghijk")));
}
