//! Le serveur partagé de l'agent, que la fenêtre joint à son adresse
//! (SV-240, ADR 0016) : rien n'est lancé, et rien ne s'écrit sur le disque,
//! ni journal ni cache — ceux du serveur sont à lui.
//!
//! **Le jeton ne passe jamais par la ligne de commande**, que tout
//! processus du poste lit. Il est lu dans l'environnement, sous la variable
//! que `--token-env` nomme, sinon sous `SVAROG_MCP_TOKEN`, celle que le
//! serveur lit lui-même, et aux mêmes règles que lui
//! (`cmd/svarog-mcp/src/http/guard.rs`) : blancs d'entourage retirés, une
//! valeur vide ou faite de blancs n'est pas un jeton. Une valeur qui n'est
//! pas de l'Unicode est lue avec perte, comme le serveur lit la sienne
//! (`environment`, `cmd/svarog-mcp/src/main.rs`) : abîmée, elle sera
//! refusée par la porte, refus que la fenêtre montre. Le jeton n'est écrit
//! nulle part : `SecretString` le masque jusque dans `Debug`.
//!
//! **Une variable nommée qui ne porte rien est une ligne fausse** :
//! `--token-env` dit qu'un jeton est voulu, et une faute de frappe dans le
//! nom ferait partir la fenêtre sans lui, refusée par la porte comme d'un
//! mauvais jeton, sans que rien ne nomme la variable. `SVAROG_MCP_TOKEN`
//! absente, au contraire, veut dire un serveur sans jeton.

use std::ffi::{OsStr, OsString};

use svarog_platform::secret::SecretString;
use svarog_review::{HttpServer, ProjectPath};

use crate::args::Http;

/// La variable du jeton quand la ligne n'en nomme aucune.
const TOKEN_VARIABLE: &str = "SVAROG_MCP_TOKEN";

/// La variable que `--token-env` nomme ne porte aucun jeton.
#[derive(Debug, thiserror::Error)]
#[error("--token-env {} : variable absente ou vide", .0.to_string_lossy())]
pub struct Unset(OsString);

/// Le serveur que `args` désigne, à qui la fenêtre fera ouvrir `project`
/// s'il n'en tient aucun ; `environment` rend la valeur d'une variable,
/// `std::env::var_os` hors des épreuves.
///
/// # Errors
///
/// [`Unset`] si `--token-env` nomme une variable qui ne porte aucun jeton.
pub fn server(
    args: Http,
    project: Option<ProjectPath>,
    environment: impl Fn(&OsStr) -> Option<OsString>,
) -> Result<HttpServer, Unset> {
    let named = args.token_env.as_deref();
    let token = token(environment(variable(named)));
    if let (Some(named), None) = (named, &token) {
        return Err(Unset(named.to_owned()));
    }
    Ok(HttpServer {
        url: args.url,
        token,
        project,
        patience: crate::PATIENCE,
    })
}

/// La variable qui porte le jeton : celle que la ligne nomme, sinon celle
/// du serveur.
fn variable(named: Option<&OsStr>) -> &OsStr {
    named.unwrap_or_else(|| OsStr::new(TOKEN_VARIABLE))
}

/// Le jeton que `value` porte, s'il en porte un.
fn token(value: Option<OsString>) -> Option<SecretString> {
    let value = value?;
    let trimmed = value.to_string_lossy();
    let trimmed = trimmed.trim();
    (!trimmed.is_empty()).then(|| SecretString::new(trimmed))
}

#[cfg(test)]
mod tests;
