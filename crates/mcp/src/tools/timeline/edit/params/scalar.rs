//! Les nombres d'un réglage de piste ou de clip, lus et bornés : un
//! volume, un panoramique, une vitesse. Hors de `setting.rs`, qui
//! passerait 300 lignes (SV-447).

use serde_json::{Value, json};
use svarog_timeline::{Pan, Ratio, Volume};

use crate::error::adapter::{INVALID_PARAMS, INVALID_SPEED, INVALID_VOLUME};
use crate::error::{ToolError, tool_error};

/// Le volume de `percent` centièmes ; `sound.rs` le lit aussi.
pub(super) fn volume(percent: u16) -> Result<Volume, ToolError> {
    Volume::new(percent).map_err(|refusal| {
        tool_error(INVALID_VOLUME, refusal.to_string())
            .with_details(json!({ "parameter": "volume" }))
    })
}

/// Le panoramique `value`.
pub(super) fn pan(value: i32) -> Result<Pan, ToolError> {
    Pan::new(value).map_err(|refusal| {
        tool_error(INVALID_PARAMS, format!("pan : {refusal}"))
            .with_details(json!({ "parameter": "pan" }))
    })
}

/// La vitesse qu'écrit `text`, lue par la grammaire du domaine, zéro
/// compris : c'est au domaine de le refuser.
pub(super) fn speed(text: &str) -> Result<Ratio, ToolError> {
    serde_json::from_value(Value::String(text.to_owned())).map_err(|refusal| {
        tool_error(INVALID_SPEED, format!("speed « {text} » : {refusal}"))
            .with_details(json!({ "parameter": "speed" }))
    })
}
