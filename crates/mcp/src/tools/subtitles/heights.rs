//! Les hauteurs des sous-titres incrustés par passage (SV-486), dans les
//! mots de `subtitles_set` : lues sous `style.positions`, relues telles
//! quelles par `subtitles_get`, posées aussi par `timeline_inspect` quand
//! `fix` écarte les répliques d'un sujet qui bouge.

use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::{Bottom, CaptionHeight};

use crate::error::adapter::{INVALID_PARAMS, INVALID_TIME};
use crate::error::{ToolError, tool_error};
use crate::tools::time;

/// Une hauteur sur un passage : la réplique qui y commence la garde
/// pour toute sa durée.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct HeightParams {
    /// Le début du passage, inclus : `"1.5"`, `"00:00:01.500"` ou
    /// `"3/2"`.
    from: String,
    /// Sa fin, exclue, après `from`.
    to: String,
    /// Le bas du texte, en pour cent de la hauteur de l'image depuis le
    /// haut : `90` le pose à 90 %, `50` au milieu.
    #[schemars(range(min = 0, max = 100))]
    y: i32,
}

/// Les hauteurs du domaine que `written` nomme.
///
/// # Errors
///
/// `invalid_time` sur une borne mal écrite, négative, ou une fin qui
/// n'est pas après le début ; `invalid_params` sur un `y` hors de 0 à 100.
pub(super) fn heights(written: &[HeightParams]) -> Result<Vec<CaptionHeight>, ToolError> {
    written.iter().map(height).collect()
}

/// La hauteur que `written` nomme.
fn height(written: &HeightParams) -> Result<CaptionHeight, ToolError> {
    let from = time::read(&written.from, "style.positions.from")?;
    let to = time::read(&written.to, "style.positions.to")?;
    if from.num() < 0 || to <= from {
        return Err(tool_error(
            INVALID_TIME,
            format!(
                "passage « {} » à « {} » : un début positif, une fin après lui",
                written.from, written.to
            ),
        )
        .with_details(json!({ "parameter": "style.positions" })));
    }
    let y = Bottom::new(written.y).map_err(|refusal| {
        tool_error(INVALID_PARAMS, format!("style.positions.y : {refusal}"))
            .with_details(json!({ "parameter": "style.positions.y" }))
    })?;
    Ok(CaptionHeight { from, to, y })
}

/// Les hauteurs telles que l'agent les redonnerait.
pub(crate) fn written(heights: &[CaptionHeight]) -> Value {
    heights
        .iter()
        .map(|height| {
            json!({
                "from": time::compact(height.from),
                "to": time::compact(height.to),
                "y": height.y.value(),
            })
        })
        .collect()
}
