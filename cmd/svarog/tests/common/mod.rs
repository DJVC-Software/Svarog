//! Ce que les bancs d'essai du binaire partagent : le lancer comme un
//! script le ferait, lire ce qu'il écrit.

use std::error::Error as StdError;
use std::io;
use std::process::{Command, Output};

/// `CARGO_BIN_EXE_svarog` est le binaire que cargo vient de construire.
///
/// La CI pose `RUST_LOG=debug` : sans l'ôter, le journal s'ajouterait à
/// stderr et une erreur JSON n'y serait plus seule.
pub fn svarog(args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_svarog"))
        .args(args)
        .env_remove("RUST_LOG")
        .env_remove("SVAROG_LOG_FORMAT")
        .output()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Sous `--json`, stderr ne porte que des objets JSON, un par ligne : ceux
/// du journal quand il y va, et l'erreur rapportée, seule à porter la clé
/// `error`.
pub fn json_error(stderr: &[u8]) -> Result<serde_json::Value, Box<dyn StdError>> {
    let text = text(stderr);
    let mut errors = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let value: serde_json::Value = serde_json::from_str(line)?;
        assert!(value.is_object(), "{line}");
        if value.get("error").is_some() {
            errors.push(value);
        }
    }
    let [error] = errors.as_slice() else {
        return Err(format!("stderr sans erreur JSON unique :\n{text}").into());
    };
    Ok(error.clone())
}
