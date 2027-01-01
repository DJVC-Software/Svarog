//! Un rendu qui attendrait le pré-rendu d'un bloc (SV-525) : refusé,
//! jamais rendu avec un trou à la place du bloc.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use svarog_media::MediaIndex;
use svarog_timeline::{MediaId, Timeline};

use crate::error::adapter::NEST_PENDING;
use crate::error::{ToolError, text, tool_error};

/// Rien, ou le refus d'un rendu dont un clip de `timeline` cite un bloc
/// que `index` ne sert pas encore d'un fichier.
pub(in crate::tools) fn unrendered(
    timeline: &Timeline,
    index: &MediaIndex,
) -> Result<(), ToolError> {
    let cited: BTreeSet<MediaId> = timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
        .map(|clip| clip.media)
        .collect();
    let waiting: Vec<Value> = cited
        .into_iter()
        .filter(|id| index.nested(*id).is_some() && index.entry(*id).is_none())
        .map(text)
        .collect();
    if waiting.is_empty() {
        return Ok(());
    }
    let message = format!(
        "{} bloc(s) imbriqué(s) sans pré-rendu fini : attendre le pré-rendu \
         (media_list dit où il en est, nested.state)",
        waiting.len()
    );
    Err(tool_error(NEST_PENDING, message).with_details(json!({ "media_ids": waiting })))
}
