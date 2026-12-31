//! Le refus d'un appel qui n'a pas rendu dans son délai (SV-493).

use std::time::Duration;

use serde_json::json;

use crate::error::{ToolError, tool_error};

/// L'appel a dépassé son délai limite : `details.tool` le nomme,
/// `details.limit_ms` dit le délai. Le serveur a cessé d'attendre et
/// répond ; ce qu'un `project_open` avait pris, son verrou, est rendu.
///
/// Le même code que la table des médias donne à un processus ffmpeg tué à
/// son délai (`error/media.rs`, qui lit cette constante) : les deux disent
/// une attente qui a cessé, et l'agent y réagit pareil — réessayer plus
/// tard, ou sur moins. Deux codes pour une même réaction en feraient deux
/// refus à apprendre.
pub(crate) const TIMEOUT: &str = "timeout";

/// Le refus de `tool`, resté sans réponse pendant `limit`.
pub(crate) fn timed_out(tool: &str, limit: Duration) -> ToolError {
    tool_error(
        TIMEOUT,
        format!("{tool} : aucune réponse en {} s", limit.as_secs()),
    )
    .with_details(json!({ "tool": tool, "limit_ms": millis(limit) }))
}

/// Une durée en millisecondes entières (ADR 0003), saturée.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
