//! La stabilisation dans `timeline_edit` (SV-522) : l'annulation d'une
//! analyse, qui n'est pas une écriture, et la relance de celles qu'un
//! réglage demande.

use rmcp::model::CallToolResult;
use serde_json::json;
use svarog_timeline::Error;

use super::params::{ClipSetting, Edit, Op};
use crate::error::{ToolError, ToolFailure, text};
use crate::server::SvarogServer;

impl SvarogServer {
    /// L'arrêt de l'analyse du média du clip que `edit` nomme, s'il ne
    /// demande que cela ; `None` pour toute autre opération, sans prendre
    /// le projet, que l'appelant tient peut-être déjà.
    ///
    /// # Errors
    ///
    /// `no_project` sans projet ; `unknown_clip` si aucun clip posé ne
    /// porte cet identifiant.
    pub(super) fn steady_cancelled(
        &self,
        edit: &Edit,
    ) -> Result<Option<CallToolResult>, ToolFailure> {
        let Edit::One(Op::SetClip(clip, ClipSetting::Steady(None))) = edit else {
            return Ok(None);
        };
        let service = self.project()?;
        let editor = service.editor().map_err(ToolError::from)?;
        let (_, placed) = editor
            .timeline()
            .clip(*clip)
            .ok_or(ToolError::from(Error::UnknownClip { clip: *clip }))?;
        let cancelled = self.steady_cancel(placed.media);
        let answer = json!({ "clip_id": text(*clip), "cancelled": cancelled });
        Ok(Some(CallToolResult::structured(answer)))
    }
}

/// Vrai si `edit` règle la stabilisation d'un clip : l'analyse qu'un
/// échec ou une annulation retenait repart.
pub(super) fn steadies(edit: &Edit) -> bool {
    let steady = |op: &Op| matches!(op, Op::SetClip(_, ClipSetting::Steady(Some(_))));
    match edit {
        Edit::One(op) => steady(op),
        Edit::Batch(ops) => ops.iter().any(|ranked| steady(&ranked.op)),
    }
}
