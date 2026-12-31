//! La borne d'une page de `timeline_inspect`, publiée dans le schéma et
//! appliquée par l'outil.

use serde_json::json;

use crate::error::adapter::INVALID_LIMIT;
use crate::error::{ToolError, tool_error};

/// Nombre d'éléments par page quand l'appel n'en demande pas.
const LIMIT: u32 = 50;

/// Le plus petit `limit` admis : une page vide n'est pas une page, et
/// l'agent qui en recevrait une rappellerait l'outil sans avancer.
pub(super) const LEAST: u32 = 1;

/// Le plus grand `limit` admis : une page pleine de clips tient alors sous
/// les 64 Kio de l'ADR 0007 avec de la marge, ce qu'un test mesure sur
/// `fixtures::large(10_000)`.
pub(super) const MOST: u32 = 100;

/// La borne de page demandée, ou celle par défaut.
pub(super) fn limit(asked: Option<u32>) -> Result<usize, ToolError> {
    let limit = asked.unwrap_or(LIMIT);
    if !(LEAST..=MOST).contains(&limit) {
        return Err(tool_error(
            INVALID_LIMIT,
            format!("limit {limit} : de {LEAST} à {MOST} éléments par page"),
        )
        .with_details(json!({ "parameter": "limit", "minimum": LEAST, "maximum": MOST })));
    }
    // Borné par `MOST` au-dessus : la conversion ne perd rien.
    Ok(usize::try_from(limit).unwrap_or(usize::MAX))
}
