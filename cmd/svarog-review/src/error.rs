//! Ce qui empêche la fenêtre de s'ouvrir, et le code de sortie qui le dit.

use std::io;
use std::process::ExitCode;

use svarog_platform::config;
use svarog_platform::paths;
use svarog_review::{FontError, HttpError, PathError, ServeError, SpawnError};

use crate::{args, http, server};

/// Ce qui empêche la fenêtre de s'ouvrir.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Args(#[from] args::Error),
    #[error("{0}")]
    Token(#[from] http::Unset),
    #[error("{0}")]
    Font(#[from] FontError),
    #[error("résoudre le chemin du projet : {0}")]
    Absolute(io::Error),
    #[error("{0}")]
    Path(#[from] PathError),
    #[error("charger la configuration : {0}")]
    Config(#[from] config::Error),
    #[error("résoudre les répertoires : {0}")]
    Paths(#[from] paths::Error),
    #[error("{0}")]
    Server(#[from] server::Unwritable),
    #[error("démarrer le runtime : {0}")]
    Runtime(io::Error),
    #[error("{0}")]
    Spawn(#[from] SpawnError),
    #[error("{0}")]
    Http(#[from] HttpError),
    #[error("{0}")]
    Serve(#[from] ServeError),
    #[error("créer le dossier des extensions : {0}")]
    Extensions(io::Error),
    #[error("ouvrir la fenêtre : {0}")]
    Window(#[from] eframe::Error),
    #[error("créer le dossier des conversions : {0}")]
    Conversions(io::Error),
    #[error("créer la bibliothèque : {0}")]
    Library(io::Error),
}

/// Le code de sortie de `error` : 2 pour la ligne de commande, comme
/// `svarog-mcp`, dont une variable que `--token-env` nomme sans jeton est
/// une faute ; 1 pour le reste.
pub(crate) fn exit_code(error: &Error) -> ExitCode {
    if matches!(error, Error::Args(_) | Error::Token(_)) {
        ExitCode::from(2)
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::ffi::OsString;

    use super::*;
    use crate::args::Args;

    /// La mutation qu'il tue : la variable nommée sans jeton sortie par 1,
    /// comme un poste qui ne sert pas la ligne.
    #[test]
    fn a_token_variable_without_a_token_exits_like_a_wrong_line() -> Result<(), Box<dyn StdError>> {
        let line = [
            "--url",
            "http://127.0.0.1:7777/mcp",
            "--token-env",
            "MON_JETON",
        ];
        let Args::Http(shared) = Args::parse(line.map(OsString::from))? else {
            return Err("attache enfant".into());
        };
        let unset = http::server(shared, None, |_| None).err();
        let error = Error::from(unset.ok_or("variable absente acceptée")?);
        assert_eq!(exit_code(&error), ExitCode::from(2));
        Ok(())
    }
}
