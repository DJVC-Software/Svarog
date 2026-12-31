//! Ce que la fabrique refuse, et dans quel ordre : le moteur non livré, la
//! clé absente, le mode hors ligne.

use super::*;

#[test]
fn piper_is_refused_by_naming_the_ticket_the_variable_and_what_it_accepts() {
    let refused = refusal(&wanting(SynthesizerKind::Piper, false), &env(&[]));
    assert_eq!(
        refused,
        Some(SynthesizerUnavailable::NotShipped {
            provider: Provider::Piper,
            ticket: "SV-099",
            variable: "SVAROG_TTS",
            shipped: &["elevenlabs", "google-tts"],
        })
    );
}

#[test]
fn a_remote_service_without_its_key_names_the_variable_to_set() {
    for (kind, provider, variable) in [
        (
            SynthesizerKind::ElevenLabs,
            Provider::ElevenLabs,
            "ELEVENLABS_API_KEY",
        ),
        (
            SynthesizerKind::GoogleTts,
            Provider::GoogleTts,
            "GOOGLE_TTS_API_KEY",
        ),
    ] {
        let refused = refusal(&wanting(kind, false), &env(&[]));
        let expected = SpeechError::MissingCredential { provider, variable };
        assert_eq!(refused, Some(SynthesizerUnavailable::Adapter(expected)));
    }
}

#[test]
fn a_variable_holding_only_blanks_counts_as_a_missing_key() {
    let blank = env(&[("ELEVENLABS_API_KEY", "  ")]);
    let refused = refusal(&wanting(SynthesizerKind::ElevenLabs, false), &blank);
    let message = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(message.contains("ELEVENLABS_API_KEY"), "{message}");
}

/// Hors ligne, les deux services distants sont refusés avant leur clé :
/// posée ou faite de blancs, le refus est le même. Une fabrique qui lirait
/// la clé avant de juger le réseau rendrait `missing_credential` sur les
/// blancs.
#[test]
fn offline_refuses_both_remote_services_before_their_key() {
    let blanks = env(&[("ELEVENLABS_API_KEY", "  "), ("GOOGLE_TTS_API_KEY", " ")]);
    for keys in [both_keys(), blanks] {
        for (kind, provider) in [
            (SynthesizerKind::ElevenLabs, Provider::ElevenLabs),
            (SynthesizerKind::GoogleTts, Provider::GoogleTts),
        ] {
            let expected = SynthesizerUnavailable::Offline {
                provider,
                variable: "SVAROG_OFFLINE",
            };
            assert_eq!(refusal(&wanting(kind, true), &keys), Some(expected));
        }
    }
}

/// Piper est local : le jour où il sera livré, le mode hors ligne ne doit
/// pas le refuser. Aujourd'hui, son refus reste le sien.
#[test]
fn offline_leaves_a_local_engine_to_its_own_refusal() {
    let refused = refusal(&wanting(SynthesizerKind::Piper, true), &env(&[]));
    assert!(
        matches!(refused, Some(SynthesizerUnavailable::NotShipped { .. })),
        "{refused:?}"
    );
}
