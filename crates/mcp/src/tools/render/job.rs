//! La tâche que `render_start` soumet : l'instantané de la timeline du
//! projet ouvert, l'index de ses médias, la sortie et ses sous-titres.

use std::sync::Arc;

use rmcp::model::ErrorData;
use svarog_project::LanguageTag;
use svarog_render::{RenderJob, RenderOutput};
use svarog_timeline::Timeline;

use super::subtitles;
use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;

impl SvarogServer {
    /// La tâche à soumettre : l'instantané de la timeline du projet
    /// ouvert, l'index de ses médias, la sortie demandée, et les
    /// sous-titres de `language` si l'appel en nomme une.
    ///
    /// La garde du projet meurt avec cet appel, avant tout `await` :
    /// tenue au travers, le futur ne serait plus `Send` et ne
    /// compilerait pas.
    pub(super) fn job(
        &self,
        output: RenderOutput,
        language: Option<&LanguageTag>,
    ) -> Result<RenderJob, ToolFailure> {
        let service = self.project()?;
        let attached = language
            .map(|tag| subtitles::attached(&service, tag))
            .transpose()?;
        let editor = service.editor().map_err(ToolError::from)?;
        let timeline = snapshot(editor.timeline())?;
        let media = Arc::new(service.media().index().clone());
        let output = RenderOutput {
            subtitles: attached,
            ..output
        };
        Ok(RenderJob::new(timeline, media, output, None).map_err(ToolError::from)?)
    }
}

/// La timeline telle qu'elle est à cet instant, relue de son écriture.
///
/// C'est l'instantané que `render/domain.rs` demande à l'appelant : une
/// `Timeline` ne se clone pas — elle porte le générateur d'identifiants —
/// et le rendu ne doit pas suivre les éditions qui viendront.
fn snapshot(timeline: &Timeline) -> Result<Arc<Timeline>, ToolFailure> {
    serde_json::to_value(timeline)
        .and_then(serde_json::from_value)
        .map(Arc::new)
        .map_err(|error| {
            // L'éditeur tient une timeline qui satisfait ses invariants :
            // elle se relit de son écriture. Si elle ne le faisait pas, ce
            // ne serait pas un appel à corriger mais le serveur à réparer,
            // ce que l'ADR 0007 range en `-32603` — comme le verrou
            // empoisonné, et pour la même raison.
            let _ = error;
            ToolFailure::Broken(ErrorData::internal_error(
                "l'instantané de la timeline ne se relit pas",
                None,
            ))
        })
}
