//! Le code que chaque cause vaut, cause par cause : celles de la frontière
//! (clap, configuration, journal) provoquées pour de vrai, celles des cas
//! d'usage (`media`, stdout) construites à la main.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use clap::Parser;
use svarog_platform::config::{Config, Sources};
use svarog_platform::log::{LogConfig, LogFormat};

use super::*;
use crate::args::Cli;

type TestResult = Result<(), Box<dyn StdError>>;

fn refused(args: &[&str]) -> Result<Error, Box<dyn StdError>> {
    match Cli::try_parse_from(args) {
        Ok(_) => Err(format!("clap a accepté {args:?}").into()),
        Err(source) => Ok(Error::Args { source }),
    }
}

fn config_failure(sources: &Sources) -> Result<Error, Box<dyn StdError>> {
    match Config::load(sources) {
        Ok(_) => Err(format!("la configuration {sources:?} s'est chargée").into()),
        Err(source) => Ok(Error::from(source)),
    }
}

#[test]
fn a_refused_command_line_is_a_usage_error_with_a_one_line_message() -> TestResult {
    let error = refused(&["svarog", "inexistant"])?;
    assert_eq!(error.exit(), Exit::Usage);
    let message = error.to_string();
    assert!(message.contains("inexistant"), "{message}");
    assert_eq!(message.lines().count(), 1, "{message}");
    assert!(!message.starts_with("error:"), "{message}");
    Ok(())
}

#[test]
fn a_refused_value_keeps_the_possible_values_on_its_one_line() -> TestResult {
    let error = refused(&["svarog", "--log-level", "loud", "transcribe"])?;
    let message = error.to_string();
    assert_eq!(message.lines().count(), 1, "{message}");
    assert!(message.contains("'loud'"), "{message}");
    assert!(
        message.contains("[possible values: trace, debug, info, warn, error]"),
        "{message}"
    );
    assert!(message.contains("--help"), "{message}");
    Ok(())
}

#[test]
fn a_configuration_file_that_does_not_read_is_an_input_error() -> TestResult {
    let sources = Sources {
        env: BTreeMap::new(),
        file: Some(PathBuf::from("/nonexistent/svarog-cli/config.toml")),
    };
    assert_eq!(config_failure(&sources)?.exit(), Exit::Input);
    Ok(())
}

#[test]
fn a_configuration_file_that_does_not_parse_is_a_usage_error() -> TestResult {
    let path = std::env::temp_dir().join(format!(
        "svarog-cli-{}-unknown-key.toml",
        std::process::id()
    ));
    fs::write(&path, "[log]\nlevel = \"info\"\n")?;
    let sources = Sources {
        env: BTreeMap::new(),
        file: Some(path.clone()),
    };
    let error = config_failure(&sources);
    fs::remove_file(&path)?;
    assert_eq!(error?.exit(), Exit::Usage);
    Ok(())
}

#[test]
fn an_invalid_configuration_variable_is_a_usage_error() -> TestResult {
    for (name, value) in [
        ("SVAROG_LOG_FORMAT", "xml"),
        ("SVAROG_OFFLINE", "yes"),
        ("SVAROG_TTS", "azure"),
    ] {
        let sources = Sources {
            env: BTreeMap::from([(name.to_owned(), value.to_owned())]),
            file: None,
        };
        assert_eq!(config_failure(&sources)?.exit(), Exit::Usage, "{name}");
    }
    Ok(())
}

#[test]
fn a_log_file_that_does_not_open_is_an_input_error() -> TestResult {
    let config = LogConfig {
        filter: "info".to_owned(),
        format: LogFormat::Text,
        file: Some(PathBuf::from("/nonexistent/svarog-cli/journal.log")),
    };
    let Err(source) = log::init(config) else {
        return Err("un fichier sous un dossier absent s'est ouvert".into());
    };
    assert_eq!(Error::from(source).exit(), Exit::Input);
    Ok(())
}

#[test]
fn an_invalid_log_filter_is_a_usage_error() -> TestResult {
    let config = LogConfig {
        filter: "svarog=loud".to_owned(),
        format: LogFormat::Text,
        file: None,
    };
    let Err(source) = log::init(config) else {
        return Err("un filtre invalide a été accepté".into());
    };
    assert_eq!(Error::from(source).exit(), Exit::Usage);
    Ok(())
}

#[test]
fn a_media_that_is_missing_truncated_or_unplayable_is_an_input_error() {
    let path = PathBuf::from("clip.mp4");
    let inputs = [
        svarog_media::Error::NotFound { path: path.clone() },
        svarog_media::Error::Unreadable {
            path: path.clone(),
            source: io::Error::other("moov atom not found"),
        },
        svarog_media::Error::Unsupported {
            path,
            reason: "ni vidéo ni audio".to_owned(),
        },
    ];
    for source in inputs {
        let message = source.to_string();
        let error = Error::from(source);
        assert_eq!(error.exit(), Exit::Input, "{error}");
        assert_eq!(
            error.to_string(),
            message,
            "le message de media passe tel quel"
        );
    }
}

#[test]
fn a_probe_past_its_deadline_is_an_execution_error() {
    let error = Error::from(svarog_media::Error::Timeout {
        path: PathBuf::from("clip.mp4"),
    });
    assert_eq!(error.exit(), Exit::Execution);
    assert!(error.to_string().contains("clip.mp4"), "{error}");
}

#[test]
fn missing_ffmpeg_binaries_are_an_execution_error_naming_where_it_looked() {
    let error = Error::from(BinariesError::NotFound {
        searched: vec![PathBuf::from("/opt/ffmpeg/bin")],
    });
    assert_eq!(error.exit(), Exit::Execution);
    let message = error.to_string();
    assert!(message.contains("introuvables"), "{message}");
    assert!(message.contains("/opt/ffmpeg/bin"), "{message}");
}

#[test]
fn a_closed_stdout_and_a_dead_runtime_are_execution_errors() {
    let output = Error::Output {
        source: io::Error::from(io::ErrorKind::BrokenPipe),
    };
    assert_eq!(output.exit(), Exit::Execution);
    assert!(
        output.to_string().starts_with("écrire le résultat : "),
        "{output}"
    );
    let runtime = Error::Runtime {
        source: io::Error::other("threads"),
    };
    assert_eq!(runtime.exit(), Exit::Execution);
    assert!(
        runtime.to_string().starts_with("démarrer l'exécuteur : "),
        "{runtime}"
    );
}

/// Le code de chaque refus du rendu, nommé un à un.
///
/// Écrite ici à la main, et non lue de `render_exit` : un test qui
/// relirait le `match` qu'il juge ne jugerait rien. Confrontée aux
/// exemplaires du domaine (`svarog_render::fixtures::errors`), un par
/// variante — une variante nouvelle n'a pas de ligne, et le test tombe en
/// la nommant.
const RENDER_CODES: [(&str, Exit); 31] = [
    ("RangeOutsideTimeline", Exit::Input),
    ("RangeOffFrame", Exit::Input),
    ("EmptyOutputPath", Exit::Input),
    // Un index présenté ailleurs ne vient pas de la ligne de commande :
    // la CLI ne proxifie aucun index, donc y arriver serait un câblage
    // fautif, du moteur et non de l'appel.
    ("PresentedMediaIndex", Exit::Execution),
    ("CrfOutOfRange", Exit::Input),
    ("IncompatibleContainer", Exit::Input),
    ("PercentOutOfRange", Exit::Execution),
    ("EmptyGraph", Exit::Execution),
    ("UnproducedOutput", Exit::Execution),
    ("Unsupported", Exit::Input),
    ("EmptyTimeline", Exit::Input),
    ("NoVideoTrack", Exit::Input),
    ("UnknownMedia", Exit::Input),
    ("FontNotFound", Exit::Input),
    ("SpeedOutOfRange", Exit::Input),
    ("TransitionWithoutHandle", Exit::Input),
    ("TransitionOutsideTimeline", Exit::Input),
    ("TransitionShorterThanAFrame", Exit::Input),
    ("TimeOverflow", Exit::Input),
    ("Srt", Exit::Input),
    ("SubtitleFontName", Exit::Input),
    ("SubtitlePathNotUtf8", Exit::Input),
    ("FrameTooNarrow", Exit::Input),
    ("FrameMismatch", Exit::Input),
    ("File", Exit::Execution),
    ("Spawn", Exit::Execution),
    ("FrameSize", Exit::Execution),
    ("Follow", Exit::Execution),
    ("Ffmpeg", Exit::Execution),
    ("Worker", Exit::Execution),
    ("Cancelled", Exit::Interrupted),
];

#[test]
fn every_render_refusal_carries_its_documented_code() -> TestResult {
    let expected: BTreeMap<&str, Exit> = RENDER_CODES.into_iter().collect();
    let mut seen = BTreeMap::new();
    for refusal in svarog_render::fixtures::errors()? {
        let name = svarog_render::fixtures::variant_name(&refusal);
        let wanted = *expected
            .get(name)
            .ok_or_else(|| format!("{name} : variante sans code attendu"))?;
        assert_eq!(Error::from(refusal).exit(), wanted, "{name}");
        seen.insert(name, wanted);
    }
    assert_eq!(seen, expected, "une ligne attendue sans exemplaire");
    Ok(())
}

/// Ce que Ctrl-C doit produire, et la seule cause qui le produit.
///
/// L'unicité s'établit sur `render_exit` parcouru par les exemplaires du
/// domaine, jamais sur `RENDER_CODES` : filtrer une constante déclarée
/// dans ce fichier ne lirait que le test lui-même, et aucune modification
/// du code de production ne pourrait le faire tomber.
#[test]
fn only_a_cancelled_render_exits_four() -> TestResult {
    let mut interrupted = Vec::new();
    for refusal in svarog_render::fixtures::errors()? {
        let name = svarog_render::fixtures::variant_name(&refusal);
        if Error::from(refusal).exit() == Exit::Interrupted {
            interrupted.push(name);
        }
    }
    assert_eq!(interrupted, ["Cancelled"]);
    assert_eq!(
        Error::from(svarog_render::Error::Cancelled).exit(),
        Exit::Interrupted
    );
    Ok(())
}

#[test]
fn a_project_that_does_not_read_is_an_input_error_naming_the_file() {
    let error = Error::from(svarog_project::Error::Unreadable {
        path: PathBuf::from("montage.svarog"),
        source: io::Error::from(io::ErrorKind::NotFound),
    });
    assert_eq!(error.exit(), Exit::Input);
    assert!(error.to_string().contains("montage.svarog"), "{error}");
}

#[test]
fn a_render_the_queue_forgot_is_an_execution_error() {
    assert_eq!(Error::RenderLost.exit(), Exit::Execution);
}
