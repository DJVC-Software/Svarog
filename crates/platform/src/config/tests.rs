//! `Config::load` contre des sources en mémoire et des fichiers TOML
//! temporaires : défauts, précédence, variables refusées.

use std::error::Error as StdError;

use super::*;
use crate::log::LogFormat;
use crate::paths::Paths;

type TestResult = Result<(), Box<dyn StdError>>;

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

// Un fichier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn write_temp(name: &str, content: &str) -> std::io::Result<PathBuf> {
    let path = std::env::temp_dir().join(format!(
        "svarog-platform-{}-{name}.toml",
        std::process::id()
    ));
    fs::write(&path, content)?;
    Ok(path)
}

#[test]
fn without_file_nor_variables_the_defaults_apply() -> TestResult {
    let config = Config::load(&Sources::default())?;
    assert!(!config.offline);
    assert_eq!(config.tts, SynthesizerKind::Piper);
    assert_eq!(config.log.filter, "info");
    assert_eq!(config.log.format, LogFormat::Auto);
    assert_eq!(config.paths, PathOverrides::default());
    Ok(())
}

#[test]
fn svarog_offline_1_turns_offline_on_and_nothing_else() -> TestResult {
    let sources = Sources {
        env: env(&[("SVAROG_OFFLINE", "1")]),
        file: None,
    };
    let config = Config::load(&sources)?;
    assert!(config.offline);
    assert_eq!(
        Config {
            offline: false,
            ..config
        },
        Config::default()
    );
    Ok(())
}

#[test]
fn svarog_offline_0_turns_offline_off_even_when_the_file_says_on() -> TestResult {
    let file = write_temp("offline", "offline = true\n")?;
    let from_file = Config::load(&Sources {
        env: BTreeMap::new(),
        file: Some(file.clone()),
    })?;
    let from_env = Config::load(&Sources {
        env: env(&[("SVAROG_OFFLINE", "0")]),
        file: Some(file.clone()),
    })?;
    fs::remove_file(file)?;
    assert!(from_file.offline);
    assert!(!from_env.offline);
    Ok(())
}

#[test]
fn an_offline_value_other_than_1_or_0_is_named_in_the_error() {
    let sources = Sources {
        env: env(&[("SVAROG_OFFLINE", "yes")]),
        file: None,
    };
    let message = Config::load(&sources)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("SVAROG_OFFLINE=yes"), "{message}");
}

#[test]
fn svarog_tts_names_the_synthesizer_and_nothing_else() -> TestResult {
    let sources = Sources {
        env: env(&[("SVAROG_TTS", "elevenlabs")]),
        file: None,
    };
    let config = Config::load(&sources)?;
    assert_eq!(config.tts, SynthesizerKind::ElevenLabs);
    assert_eq!(
        Config {
            tts: SynthesizerKind::Piper,
            ..config
        },
        Config::default()
    );
    Ok(())
}

#[test]
fn the_tts_variable_wins_over_the_name_written_in_the_file() -> TestResult {
    let file = write_temp("tts", "tts = \"google-tts\"\n")?;
    let from_file = Config::load(&Sources {
        env: BTreeMap::new(),
        file: Some(file.clone()),
    })?;
    let from_env = Config::load(&Sources {
        env: env(&[("SVAROG_TTS", "elevenlabs")]),
        file: Some(file.clone()),
    })?;
    fs::remove_file(file)?;
    assert_eq!(from_file.tts, SynthesizerKind::GoogleTts);
    assert_eq!(from_env.tts, SynthesizerKind::ElevenLabs);
    Ok(())
}

#[test]
fn an_unknown_tts_variable_is_named_in_the_error_with_the_admitted_names() {
    let sources = Sources {
        env: env(&[("SVAROG_TTS", "azure")]),
        file: None,
    };
    let message = Config::load(&sources)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("SVAROG_TTS=azure"), "{message}");
    assert!(
        message.contains("piper, elevenlabs, google-tts"),
        "{message}"
    );
}

#[test]
fn svarog_cache_dir_overrides_the_default_cache_directory() -> TestResult {
    let chosen = PathBuf::from("/tmp/svarog-cache-from-env");
    let sources = Sources {
        env: env(&[("SVAROG_CACHE_DIR", "/tmp/svarog-cache-from-env")]),
        file: None,
    };
    let paths = Paths::resolve(&Config::load(&sources)?.paths)?;
    assert_eq!(paths.cache, chosen);
    assert_ne!(paths.data, chosen);
    Ok(())
}

#[test]
fn svarog_ffmpeg_dir_names_the_ffmpeg_directory_and_nothing_else() -> TestResult {
    let sources = Sources {
        env: env(&[("SVAROG_FFMPEG_DIR", "/opt/ffmpeg/bin")]),
        file: None,
    };
    let paths = Config::load(&sources)?.paths;
    assert_eq!(paths.ffmpeg, Some(PathBuf::from("/opt/ffmpeg/bin")));
    assert_eq!(
        PathOverrides {
            ffmpeg: None,
            ..paths
        },
        PathOverrides::default()
    );
    Ok(())
}

#[test]
fn a_variable_wins_over_the_file_which_wins_over_the_default() -> TestResult {
    let file = write_temp(
        "precedence",
        "[log]\nfilter = \"debug\"\nformat = \"json\"\n\n[paths]\ncache = \"/from-file\"\ndata = \"/from-file-data\"\n",
    )?;
    let sources = Sources {
        env: env(&[("SVAROG_CACHE_DIR", "/from-env"), ("RUST_LOG", "trace")]),
        file: Some(file.clone()),
    };
    let config = Config::load(&sources)?;
    assert_eq!(config.paths.cache, Some(PathBuf::from("/from-env")));
    assert_eq!(config.paths.data, Some(PathBuf::from("/from-file-data")));
    assert_eq!(config.paths.logs, None);
    assert_eq!(config.log.filter, "trace");
    assert_eq!(config.log.format, LogFormat::Json);
    fs::remove_file(file)?;
    Ok(())
}

#[test]
fn an_unknown_log_format_variable_is_named_in_the_error() {
    let sources = Sources {
        env: env(&[("SVAROG_LOG_FORMAT", "xml")]),
        file: None,
    };
    let message = Config::load(&sources)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("SVAROG_LOG_FORMAT=xml"), "{message}");
}

#[test]
fn an_unknown_key_in_the_file_is_refused_with_the_file_name() -> TestResult {
    let file = write_temp("unknown-key", "[log]\nlevel = \"info\"\n")?;
    let sources = Sources {
        env: BTreeMap::new(),
        file: Some(file.clone()),
    };
    let message = Config::load(&sources)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("unknown-key"), "{message}");
    assert!(message.contains("level"), "{message}");
    fs::remove_file(file)?;
    Ok(())
}

#[test]
fn a_missing_file_is_an_error_not_a_silent_default() {
    let file = PathBuf::from("/nonexistent/svarog-platform/config.toml");
    let sources = Sources {
        env: BTreeMap::new(),
        file: Some(file),
    };
    assert!(matches!(Config::load(&sources), Err(Error::Read { .. })));
}

#[test]
fn debug_ne_montre_pas_les_valeurs_de_l_environnement() {
    let mut sources = Sources::default();
    sources
        .env
        .insert("ELEVENLABS_API_KEY".into(), "sk-secret-123".into());
    let rendu = format!("{sources:?}");
    assert!(rendu.contains("ELEVENLABS_API_KEY"));
    assert!(!rendu.contains("sk-secret-123"));
}
