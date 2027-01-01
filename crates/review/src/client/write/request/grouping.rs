//! Ce qui groupe des clips, sur le fil : les liens (`link`, `unlink`) et
//! les blocs imbriqués (`nest`, `unnest`, SV-525).

use rmcp::model::JsonObject;

use super::setting::{ids, link, unlink};
use super::{fields, text};
use crate::domain::Op;

/// L'appel du lien ou du bloc que `op` porte ; vide pour une autre
/// opération, que `request.rs` ne lui passe pas.
pub(super) fn grouping(op: &Op) -> JsonObject {
    match op {
        Op::Link { clips } => link(clips),
        Op::Unlink { clip } => unlink(clip),
        Op::Nest(clips) => fields([("op", text("nest")), ("clip_ids", ids(clips))]),
        Op::Unnest(block) => fields([("op", text("unnest")), ("clip_id", text(&block.0))]),
        _ => JsonObject::new(),
    }
}
