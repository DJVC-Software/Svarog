//! Imbriquer et désimbriquer : `nest`, `unnest` (SV-525, ADR 0023).
//!
//! **Hors de la commande générique.** Imbriquer pose le contenu dans la
//! médiathèque, à côté de l'éditeur que la commande prête : c'est le
//! service qui fait les deux écritures (`ProjectService::nest`), dont
//! l'historique ne garde qu'un pas. D'où un chemin à eux, pris avant la
//! lecture des autres opérations, et le refus de les jouer dans un lot.
//!
//! **Le pré-rendu part aussitôt** (`tools/nesting`), en arrière-plan :
//! la réponse n'attend pas, et `media_list` dit où il en est.

use rmcp::model::CallToolResult;
use svarog_timeline::ClipId;

use super::params::EditParams;
use super::report::{Created, Done, report};
use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;

/// Ce que l'appel demande, ses identifiants lus.
enum Gesture {
    Nest(Vec<ClipId>),
    Unnest(ClipId),
}

impl SvarogServer {
    /// La réponse de `nest` ou d'`unnest` ; `None` pour toute autre
    /// opération, qui suit le chemin commun.
    ///
    /// # Errors
    ///
    /// `invalid_id` d'un identifiant mal écrit ; ce que le domaine refuse
    /// de la sélection ou du bloc, rien n'étant alors écrit ; `no_project`.
    pub(super) fn nesting(
        &self,
        params: &EditParams,
    ) -> Result<Option<CallToolResult>, ToolFailure> {
        let wanted = match params {
            EditParams::Nest(nest) => Gesture::Nest(nest.clips()?),
            EditParams::Unnest(unnest) => Gesture::Unnest(unnest.block()?),
            _ => return Ok(None),
        };
        let mut service = self.project()?;
        let created = match wanted {
            Gesture::Nest(clips) => {
                let (block, _) = service.nest(&clips).map_err(ToolError::from)?;
                self.nest_again(&mut service);
                Created::clip(block)
            }
            Gesture::Unnest(block) => {
                Created::pieces(service.unnest(block).map_err(ToolError::from)?)
            }
        };
        let editor = service.editor().map_err(ToolError::from)?;
        let done = Done::new(created, editor);
        Ok(Some(CallToolResult::structured(report(&done))))
    }
}
