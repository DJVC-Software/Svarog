//! Le champ `extension_effects` de `set_clip` (SV-510) : la liste entière
//! des effets qu'apportent les extensions actives, lue ici dans sa forme
//! (mots courts, valeurs typées), puis jugée contre leurs manifestes avant
//! la commande (`edit/added.rs`).

use std::collections::BTreeMap;

use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use svarog_timeline::ExtensionEffect;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

/// Un effet d'extension posé sur un clip.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct AddedParams {
    /// Le nom de l'extension, celui de son manifeste : `a-z`, `0-9`, `-`.
    extension: String,
    /// L'identifiant de l'effet dans ce manifeste.
    effect: String,
    /// Faux pour garder l'effet sans le rendre ; vrai par défaut.
    #[serde(default = "on")]
    enabled: bool,
    /// Les valeurs, par nom de paramètre : un entier, un booléen, une
    /// couleur `"#rrggbb"` ou l'identifiant d'un choix. Un paramètre
    /// absent prend son défaut.
    #[serde(default)]
    values: BTreeMap<String, Value>,
}

const fn on() -> bool {
    true
}

/// La liste `given`, dans la forme du domaine.
///
/// # Errors
///
/// `invalid_params` pour un nom qui n'est pas un mot court, ou une valeur
/// qui n'est ni un entier, ni un booléen, ni une couleur, ni un mot court.
pub(in crate::tools::timeline::edit) fn added(
    given: Vec<AddedParams>,
) -> Result<Vec<ExtensionEffect>, ToolError> {
    given
        .into_iter()
        .enumerate()
        .map(|(rank, effect)| {
            let written = serde_json::to_value(effect).unwrap_or(Value::Null);
            serde_json::from_value(written).map_err(|why| {
                tool_error(INVALID_PARAMS, format!("extension_effects[{rank}] : {why}"))
            })
        })
        .collect()
}
