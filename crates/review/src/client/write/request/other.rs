//! Les écritures qui ne partent pas par `timeline_edit` : chacune son
//! outil, ou sa forme d'appel.

use rmcp::model::CallToolRequestParams;

use super::layer::{layers, text_layer};
use super::master::mastered;
use super::{add_track, recipe, setting, subtitles, walk};
use crate::domain::Op;

/// L'appel de `op` hors de `timeline_edit` : l'historique,
/// `text_layer_edit`, `subtitles_set`, l'ajout d'une piste, la sonie d'un
/// média, le master (`audio_edit`), un lot de calques (SV-473), ou la
/// recette d'un média généré (`media_import`, SV-513).
pub(super) fn other(op: &Op) -> Option<CallToolRequestParams> {
    Some(match op {
        // Un pas à la fois : `steps` absent en compte un.
        Op::Undo => walk("timeline_undo"),
        Op::Redo => walk("timeline_redo"),
        Op::Master(master) => mastered(*master),
        Op::Layer(layer) => text_layer(layer),
        // Un lot de calques seuls part par le lot de `text_layer_edit`.
        Op::Batch(ops) => return layers(ops),
        Op::Subtitles(rewrite) => subtitles(rewrite),
        Op::AddTrack { kind, name } => add_track(*kind, name),
        Op::Normalize { media, source, .. } => setting::loudness(media, *source),
        Op::Recipe(tune) => recipe::recipe(tune),
        _ => return None,
    })
}
