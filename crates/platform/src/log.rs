//! Journal : `tracing-subscriber` sur stderr ou dans un fichier, filtre à la
//! syntaxe `RUST_LOG`, texte dans un terminal, JSON sinon.
//!
//! stdout est l'interface des binaires (protocole MCP, résultats CLI) : le
//! journal n'y écrit jamais.

use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use serde::Deserialize;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::ParseError;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::util::{SubscriberInitExt, TryInitError};

/// Réglages du journal, table `[log]` de [`crate::config::Config`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    /// Directives à la syntaxe de `RUST_LOG` (`info,svarog_media=debug`).
    pub filter: String,
    /// Format des lignes.
    pub format: LogFormat,
    /// Fichier de journal, ouvert en ajout ; `None` : stderr.
    pub file: Option<PathBuf>,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            filter: "info".to_owned(),
            format: LogFormat::Auto,
            file: None,
        }
    }
}

/// Format des lignes de journal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum LogFormat {
    /// Texte si la sortie est un terminal, JSON sinon ; un fichier n'en est
    /// jamais un.
    #[default]
    Auto,
    /// Texte lisible ; couleurs seulement dans un terminal.
    Text,
    /// Une ligne JSON par événement, pour un collecteur.
    Json,
}

impl FromStr for LogFormat {
    type Err = UnknownFormat;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "auto" => Ok(Self::Auto),
            "text" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            other => Err(UnknownFormat(other.to_owned())),
        }
    }
}

// Un seul analyseur pour le TOML et l'environnement : serde passe par `FromStr`.
impl TryFrom<String> for LogFormat {
    type Error = UnknownFormat;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        name.parse()
    }
}

/// Nom de format hors de `auto`, `text`, `json`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("format de journal inconnu « {0} » (attendu : auto, text, json)")]
pub struct UnknownFormat(pub String);

/// Échec d'initialisation du journal.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le filtre ne suit pas la syntaxe de `RUST_LOG`.
    #[error("filtre de journal « {filter} » invalide : {source}")]
    Filter {
        /// Directives refusées.
        filter: String,
        /// Détail de l'analyseur.
        source: ParseError,
    },
    /// Le fichier de journal ne s'ouvre pas.
    #[error("ouvrir le journal {} : {source}", path.display())]
    File {
        /// Fichier demandé.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// Un abonné global est déjà posé : `init` s'appelle une fois par processus.
    #[error("journal déjà initialisé : {source}")]
    AlreadyInitialized {
        /// Détail de `tracing`.
        source: TryInitError,
    },
}

/// Pose l'abonné global `tracing`, sur stderr ou dans le fichier demandé.
/// Une fois, par le binaire.
///
/// # Errors
///
/// [`Error::Filter`] si les directives sont invalides, [`Error::File`] si le
/// fichier ne s'ouvre pas, [`Error::AlreadyInitialized`] si un abonné global
/// existe déjà.
pub fn init(config: LogConfig) -> Result<(), Error> {
    let LogConfig {
        filter,
        format,
        file,
    } = config;
    let directives =
        EnvFilter::try_new(&filter).map_err(|source| Error::Filter { filter, source })?;
    // Un seul type de constructeur quelle que soit la cible : sans cette boîte,
    // chaque combinaison cible × format serait une branche.
    let (writer, is_tty) = match file {
        Some(path) => (BoxMakeWriter::new(Arc::new(open(&path)?)), false),
        None => (BoxMakeWriter::new(io::stderr), io::stderr().is_terminal()),
    };
    let builder = tracing_subscriber::fmt()
        .with_env_filter(directives)
        .with_writer(writer);
    let result = if wants_json(format, is_tty) {
        builder.json().finish().try_init()
    } else {
        builder.with_ansi(is_tty).finish().try_init()
    };
    result.map_err(|source| Error::AlreadyInitialized { source })
}

// En ajout : deux lancements successifs s'accumulent dans le même fichier au
// lieu de s'effacer.
fn open(path: &Path) -> Result<File, Error> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|source| Error::File {
            path: path.to_path_buf(),
            source,
        })
}

fn wants_json(format: LogFormat, is_tty: bool) -> bool {
    match format {
        LogFormat::Auto => !is_tty,
        LogFormat::Text => false,
        LogFormat::Json => true,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn auto_picks_text_in_a_terminal_and_json_elsewhere() {
        assert!(!wants_json(LogFormat::Auto, true));
        assert!(wants_json(LogFormat::Auto, false));
    }

    #[test]
    fn an_explicit_format_ignores_the_terminal() {
        assert!(wants_json(LogFormat::Json, true));
        assert!(!wants_json(LogFormat::Text, false));
    }

    #[test]
    fn format_names_parse_and_unknown_names_are_reported() {
        assert_eq!("auto".parse(), Ok(LogFormat::Auto));
        assert_eq!("text".parse(), Ok(LogFormat::Text));
        assert_eq!("json".parse(), Ok(LogFormat::Json));
        assert_eq!(
            "xml".parse::<LogFormat>(),
            Err(UnknownFormat("xml".to_owned()))
        );
    }

    #[test]
    fn an_invalid_filter_is_refused_before_any_subscriber_is_set() {
        let config = LogConfig {
            filter: "svarog=loud".to_owned(),
            format: LogFormat::Text,
            file: None,
        };
        let message = init(config)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(message.contains("svarog=loud"), "{message}");
    }

    #[test]
    fn a_second_init_reports_the_existing_subscriber() {
        let config = LogConfig {
            filter: "info".to_owned(),
            format: LogFormat::Text,
            file: None,
        };
        assert!(init(config.clone()).is_ok());
        assert!(matches!(
            init(config),
            Err(Error::AlreadyInitialized { .. })
        ));
    }

    // Un abonné global par processus : nextest en donne un à chaque test.
    #[test]
    fn a_log_file_receives_the_events() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::temp_dir().join(format!(
            "svarog-platform-{}-log-file.log",
            std::process::id()
        ));
        init(LogConfig {
            filter: "info".to_owned(),
            format: LogFormat::Text,
            file: Some(path.clone()),
        })?;
        tracing::info!("marqueur-svarog-3f9c");
        let content = fs::read_to_string(&path)?;
        fs::remove_file(&path)?;
        assert!(content.contains("marqueur-svarog-3f9c"), "{content}");
        Ok(())
    }

    #[test]
    fn an_unopenable_log_file_names_its_path() {
        let path = PathBuf::from("/nonexistent/svarog-platform/journal.log");
        let config = LogConfig {
            filter: "info".to_owned(),
            format: LogFormat::Text,
            file: Some(path.clone()),
        };
        let error = init(config).err();
        assert!(
            matches!(&error, Some(Error::File { path: named, .. }) if *named == path),
            "{error:?}"
        );
    }
}
