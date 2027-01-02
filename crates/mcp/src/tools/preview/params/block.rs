//! Le bloc dont `preview` montre le contenu (SV-551) : l'image et la
//! lecture d'un bloc ouvert dans la fenêtre.

use serde_json::json;
use svarog_timeline::MediaId;

use crate::error::adapter::EXCLUSIVE_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::ids;

/// Le bloc que `written` nomme, s'il en nomme un, aucun des paramètres
/// de `beside` n'étant écrit à côté.
///
/// # Errors
///
/// `exclusive_params` sur le premier paramètre de `beside` écrit avec
/// lui ; `invalid_id` sur un identifiant mal écrit.
pub(super) fn read(
    written: Option<&str>,
    beside: &[(&str, bool)],
) -> Result<Option<MediaId>, ToolError> {
    let Some(written) = written else {
        return Ok(None);
    };
    if let Some((parameter, _)) = beside.iter().find(|(_, present)| *present) {
        return Err(tool_error(
            EXCLUSIVE_PARAMS,
            format!("block montre le contenu d'un bloc : {parameter} ne l'accompagne pas"),
        )
        .with_details(json!({ "parameter": parameter })));
    }
    ids::read(written, "block").map(Some)
}
