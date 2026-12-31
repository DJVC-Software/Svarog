//! La règle « un seul réglage par appel » de `set_clip`, et celle
//! « un réglage au moins » de `set_track` (`setting.rs`).

use serde_json::json;

use crate::error::adapter::{EMPTY_UPDATE, EXCLUSIVE_PARAMS};
use crate::error::{ToolError, tool_error};

/// Le seul réglage que `fields` porte, sous le nom de la forme `op`.
///
/// # Errors
///
/// `empty_update` si aucun n'est donné ; `exclusive_params` si plusieurs
/// le sont, `details.parameter` nommant le deuxième, celui à retirer.
pub(super) fn single<T, const N: usize>(
    op: &str,
    fields: [(&'static str, Option<T>); N],
) -> Result<T, ToolError> {
    let mut given = fields
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)));
    let Some((_, setting)) = given.next() else {
        return Err(tool_error(
            EMPTY_UPDATE,
            format!("{op} sans champ à changer"),
        ));
    };
    if let Some((extra, _)) = given.next() {
        let message = format!("{extra} : un {op} ne change qu'un champ par appel");
        return Err(
            tool_error(EXCLUSIVE_PARAMS, message).with_details(json!({ "parameter": extra }))
        );
    }
    Ok(setting)
}

/// Les réglages que `fields` porte, dans l'ordre de la forme, un au moins.
///
/// # Errors
///
/// `empty_update` si aucun n'est donné.
pub(super) fn several<T, const N: usize>(
    op: &str,
    fields: [(&'static str, Option<T>); N],
) -> Result<Vec<T>, ToolError> {
    let given: Vec<T> = fields.into_iter().filter_map(|(_, value)| value).collect();
    if given.is_empty() {
        return Err(tool_error(
            EMPTY_UPDATE,
            format!("{op} sans champ à changer"),
        ));
    }
    Ok(given)
}
