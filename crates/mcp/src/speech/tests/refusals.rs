//! Les trois refus du câblage, tels que l'agent les lit : le code, et ce
//! que les détails lui donnent pour corriger.

use serde_json::json;
use svarog_speech::Error as SpeechError;

use super::*;

/// Le moteur, la variable qui l'a choisi, et les valeurs qu'elle admet ici
/// — sous l'écriture que la variable lit, pas sous le nom publié du moteur.
#[test]
fn a_synthesizer_the_binary_does_not_ship_names_the_variable_and_what_it_accepts() {
    let refusal = ToolError::from(SynthesizerUnavailable::NotShipped {
        provider: Provider::Piper,
        ticket: "SV-099",
        variable: "SVAROG_TTS",
        shipped: &["elevenlabs", "google-tts"],
    });
    assert_eq!(refusal.code, "no_synthesizer");
    assert_eq!(
        refusal.message,
        "moteur de synthèse Piper indisponible avant SV-099 ; SVAROG_TTS admet : elevenlabs, google-tts"
    );
    assert_eq!(
        refusal.details,
        Some(json!({
            "provider": "piper",
            "variable": "SVAROG_TTS",
            "accepted": ["elevenlabs", "google-tts"],
        }))
    );
}

#[test]
fn offline_names_the_remote_service_and_the_variable_to_lift() {
    let refusal = ToolError::from(offline());
    assert_eq!(refusal.code, "offline");
    assert_eq!(
        refusal.details,
        Some(json!({ "provider": "eleven_labs", "variable": "SVAROG_OFFLINE" }))
    );
}

/// La clé absente passe par la table du domaine : la variable en détails,
/// et rien qui ressemble à une valeur.
#[test]
fn a_missing_key_names_its_variable_through_the_domain_table() {
    let refusal = ToolError::from(SynthesizerUnavailable::Adapter(
        SpeechError::MissingCredential {
            provider: Provider::GoogleTts,
            variable: "GOOGLE_TTS_API_KEY",
        },
    ));
    assert_eq!(refusal.code, "missing_credential");
    assert_eq!(
        refusal.details,
        Some(json!({ "provider": "google_tts", "variable": "GOOGLE_TTS_API_KEY" }))
    );
}
