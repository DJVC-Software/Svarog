//! Un export qui attendrait une analyse (SV-522) : refusé, jamais rendu
//! non stabilisé en silence. La lecture, elle, montre le clip tel quel
//! en attendant, et la fenêtre le dit.

use serde_json::{Value, json};
use svarog_media::MediaIndex;
use svarog_timeline::Timeline;

use super::launch::UNAVAILABLE;
use crate::error::adapter::{STABILIZATION_PENDING, STABILIZATION_UNAVAILABLE};
use crate::error::{ToolError, text, tool_error};
use crate::recipes::Status;
use crate::server::SvarogServer;

/// Rien, ou le refus d'un export dont un clip stabilisé de `timeline`
/// n'a pas son analyse dans `index`, tel que `steadied` l'a nommé.
pub(in crate::tools) fn unsteadied(
    server: &SvarogServer,
    timeline: &Timeline,
    index: &MediaIndex,
) -> Result<(), ToolError> {
    let waiting: Vec<_> = super::wanted(timeline, index)
        .into_iter()
        .filter(|(_, wanted)| index.steadied(wanted.media, wanted.shakiness).is_none())
        .collect();
    if waiting.is_empty() {
        return Ok(());
    }
    let clips: Vec<Value> = waiting.iter().map(|(clip, _)| text(*clip)).collect();
    let unavailable = waiting.iter().any(|(_, wanted)| {
        matches!(
            server.steady().jobs.status(wanted.media),
            Some(Status::Failed { key, reason }) if key == wanted.key && reason == UNAVAILABLE
        )
    });
    let refusal = if unavailable {
        tool_error(STABILIZATION_UNAVAILABLE, UNAVAILABLE.to_owned())
    } else {
        let message = format!(
            "{} clip(s) stabilisé(s) sans analyse finie : attendre l'analyse \
             (media_list dit où elle en est) ou couper la stabilisation",
            clips.len()
        );
        tool_error(STABILIZATION_PENDING, message)
    };
    Err(refusal.with_details(json!({ "clip_ids": clips })))
}
