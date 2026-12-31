//! La lecture d'un identifiant à la frontière (ADR 0007) : une chaîne
//! décimale, jamais un nombre JSON.
//!
//! Un identifiant sort en chaîne parce qu'il tient dans un `u64` que le
//! JSON d'un client ne saurait pas toujours relire ; il entre donc dans la
//! même forme, et une seule : celle que le domaine sérialise. `"+12"`,
//! `"012"` et `" 12"` sont trois écritures d'une même valeur, donc deux de
//! trop — l'agent qui les compare comme des chaînes, lui, verrait trois
//! entités.
//!
//! Le domaine seul construit l'identifiant, par sa propre relecture : une
//! seconde grammaire ici finirait par diverger de la sienne.

use serde::de::DeserializeOwned;
use serde_json::json;

use crate::error::adapter::INVALID_ID;
use crate::error::{ToolError, tool_error};

/// L'identifiant qu'écrit `text`, sous le nom de paramètre `parameter`.
///
/// # Errors
///
/// `invalid_id` si `text` n'est pas la forme décimale canonique d'un
/// `u64`, avec le nom du paramètre fautif en détails.
pub(crate) fn read<T: DeserializeOwned>(
    text: &str,
    parameter: &'static str,
) -> Result<T, ToolError> {
    let refused = || {
        tool_error(
            INVALID_ID,
            format!("identifiant « {text} » : la forme décimale d'un entier est attendue"),
        )
        .with_details(json!({ "parameter": parameter }))
    };
    let raw = decimal(text).ok_or_else(refused)?;
    serde_json::from_value(json!(raw)).map_err(|_| refused())
}

/// L'entier qu'un identifiant décimal écrit : que des chiffres, et pas de
/// zéro en tête — `"0"` est le seul à en commencer un.
fn decimal(text: &str) -> Option<u64> {
    let canonical = match text.as_bytes() {
        [b'0'] => true,
        [b'1'..=b'9', rest @ ..] => rest.iter().all(u8::is_ascii_digit),
        _ => false,
    };
    canonical.then(|| text.parse().ok()).flatten()
}

#[cfg(test)]
mod tests;
