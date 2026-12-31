//! Les refus des paramètres de `timeline_inspect` qui ne vont pas
//! ensemble : `exclusive_params`, avec le paramètre en trop.

use serde_json::json;

use crate::error::adapter::EXCLUSIVE_PARAMS;
use crate::error::{ToolError, tool_error};

/// Le refus de `parameter` avec `whole`, qui lit toute la timeline.
pub(super) fn exclusive(whole: &str, parameter: &str) -> ToolError {
    tool_error(
        EXCLUSIVE_PARAMS,
        format!("{whole} lit toute la timeline : {parameter} ne l'accompagne pas"),
    )
    .with_details(json!({ "parameter": parameter }))
}

/// Le refus de `parameter` sans `with`, qu'il accompagne seulement.
pub(super) fn only(parameter: &str, with: &str) -> ToolError {
    tool_error(
        EXCLUSIVE_PARAMS,
        format!("{parameter} ne va qu'avec {with}"),
    )
    .with_details(json!({ "parameter": parameter }))
}
