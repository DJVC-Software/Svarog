//! La tâche que `render_start` soumet : l'instantané de la timeline du
//! projet ouvert, l'index de ses médias, la sortie et ses sous-titres ;
//! refusée tant qu'un média généré qu'elle cite n'a pas de fichier.

use std::collections::BTreeSet;
use std::sync::Arc;

use rmcp::model::ErrorData;
use serde_json::json;
use svarog_media::MediaIndex;
use svarog_project::LanguageTag;
use svarog_render::{RenderJob, RenderOutput};
use svarog_timeline::{MediaId, Timeline};

use super::subtitles;
use crate::error::adapter::NOT_GENERATED;
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::server::SvarogServer;
use crate::tools::{nesting, steady};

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
        let mut service = self.project()?;
        // Les blocs imbriqués d'abord : un pré-rendu déjà dans le cache
        // s'adopte ici, un qui manque se lance (SV-525).
        self.nest_again(&mut service);
        let attached = language
            .map(|tag| subtitles::attached(&service, tag))
            .transpose()?;
        let editor = service.editor().map_err(ToolError::from)?;
        ungenerated(editor.timeline(), service.media().index())?;
        nesting::unrendered(editor.timeline(), service.media().index())?;
        // Les analyses de stabilisation finies, nommées pour le rendu ;
        // une qui manque refuse l'export (SV-522).
        let media = self.steadied(&service, false);
        steady::unsteadied(self, editor.timeline(), &media)?;
        let timeline = snapshot(editor.timeline())?;
        let media = Arc::new(media);
        let output = RenderOutput {
            subtitles: attached,
            ..output
        };
        Ok(RenderJob::new(timeline, media, output, None).map_err(ToolError::from)?)
    }
}

/// Rien, ou le refus d'un rendu dont un clip cite un média généré qui
/// n'a jamais été généré (SV-512) : le rendu n'attend jamais un
/// générateur (ADR 0021), il nomme ce qu'il faut générer d'abord.
fn ungenerated(timeline: &Timeline, media: &MediaIndex) -> Result<(), ToolError> {
    let cited: BTreeSet<MediaId> = timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
        .map(|clip| clip.media)
        .collect();
    let waiting: Vec<serde_json::Value> = cited
        .into_iter()
        .filter(|id| media.generated(*id).is_some() && media.entry(*id).is_none())
        .map(text)
        .collect();
    if waiting.is_empty() {
        return Ok(());
    }
    let message = format!(
        "{} média(s) généré(s) jamais généré(s) : media_info dit où en est chacun",
        waiting.len()
    );
    Err(tool_error(NOT_GENERATED, message).with_details(json!({ "media_ids": waiting })))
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
