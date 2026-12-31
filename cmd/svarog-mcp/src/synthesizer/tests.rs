//! Ce que la fabrique construit ou refuse, selon la configuration et
//! l'environnement qu'on lui pose — jamais celui du processus, sauf pour
//! les refus qui le précèdent. Aucune épreuve ne joint le réseau :
//! construire un adaptateur distant ne fait qu'assembler son client.
//!
//! Les refus sont dans `refusals.rs` ; que les variables et les valeurs
//! qu'un refus nomme soient celles que la configuration lit, dans
//! `variables.rs`.

use std::error::Error as StdError;

use svarog_platform::config::Sources;

use super::*;

mod refusals;
mod variables;

type TestResult = Result<(), Box<dyn StdError>>;

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn cache_dir() -> PathBuf {
    std::env::temp_dir().join(format!("svarog-mcp-synth-{}", std::process::id()))
}

// Des répertoires nommés : rien ne dépend du répertoire personnel.
fn paths() -> Paths {
    Paths {
        cache: cache_dir(),
        data: cache_dir().join("donnees"),
        logs: cache_dir().join("journaux"),
    }
}

fn wanting(kind: SynthesizerKind, offline: bool) -> Wanted {
    let config = Config {
        tts: kind,
        offline,
        ..Config::default()
    };
    wanted(&config, &paths())
}

fn refusal(wanted: &Wanted, env: &BTreeMap<String, String>) -> Option<SynthesizerUnavailable> {
    build_synthesizer(wanted, env).err()
}

/// Les deux clés posées : un refus ne peut pas venir d'une clé absente.
fn both_keys() -> BTreeMap<String, String> {
    env(&[
        ("ELEVENLABS_API_KEY", "sk-cle-factice-1"),
        ("GOOGLE_TTS_API_KEY", "sk-cle-factice-2"),
    ])
}

#[test]
fn a_key_in_the_environment_builds_the_remote_adapter() -> TestResult {
    for kind in [SynthesizerKind::ElevenLabs, SynthesizerKind::GoogleTts] {
        build_synthesizer(&wanting(kind, false), &both_keys())?;
    }
    Ok(())
}

#[test]
fn the_engine_names_its_service_from_the_configuration() {
    let config = Config {
        tts: SynthesizerKind::GoogleTts,
        ..Config::default()
    };
    assert_eq!(engine(&config, &paths()).provider(), &Provider::GoogleTts);
}

#[test]
fn a_synthesis_is_rendered_in_its_own_directory_under_the_cache() {
    let chosen = wanting(SynthesizerKind::ElevenLabs, false).output_dir;
    assert_eq!(chosen, cache_dir().join("synth"));
}
