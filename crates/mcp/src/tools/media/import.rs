//! L'import d'un chemin jugé, et sa pose : ce que `media_import` fait
//! d'un fichier donné comme d'un son généré (SV-472).

use std::path::Path;

use serde_json::{Value, json};
use svarog_media::is_sequence;
use svarog_timeline::FrameRate;

use super::params::{ImportParams, refused};
use super::placed::{Laid, Placement};
use super::transition::DefaultTransitionParams;
use super::{placed, report};
use crate::error::adapter::{INVALID_FRAME_RATE, INVALID_PARAMS, PROJECT_CHANGED};
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::server::SvarogServer;
use crate::tools::paths::CheckedPath;
use crate::tools::project::params::frame_rate;

impl ImportParams {
    /// La pose demandée, s'il y en a une.
    ///
    /// # Errors
    ///
    /// `invalid_params` si `at`, `cuts` ou `snap` sont donnés sans
    /// `track`, ou `default_transition` sans `cuts` ; ceux de
    /// [`DefaultTransitionParams::judged`].
    pub(super) fn placement(&mut self) -> Result<Option<Placement>, ToolError> {
        let transition = self.default_transition.take();
        if transition.is_some() && self.cuts.is_none() {
            let message = "default_transition : ne sert qu'avec cuts, les coupes où la poser";
            return Err(refused(INVALID_PARAMS, message, "default_transition"));
        }
        let Some(track) = self.track.take() else {
            let stray = [
                ("at", self.at.is_some()),
                ("cuts", self.cuts.is_some()),
                ("snap", self.snap.is_some()),
            ];
            if let Some((name, _)) = stray.into_iter().find(|(_, given)| *given) {
                let message = format!("{name} : ne sert qu'avec track, la piste de la pose");
                return Err(refused(INVALID_PARAMS, &message, name));
            }
            return Ok(None);
        };
        Ok(Some(Placement {
            track,
            at: self.at.take(),
            cuts: self.cuts.take(),
            snap: self.snap.take(),
            transition: transition
                .map(DefaultTransitionParams::judged)
                .transpose()?,
        }))
    }

    /// La cadence demandée pour la suite en `path`, jugée.
    ///
    /// # Errors
    ///
    /// `invalid_frame_rate` si elle n'est pas une fraction que le domaine
    /// accepte, ou si `path` n'est pas une suite d'images.
    pub(super) fn frame_rate(&self, path: &Path) -> Result<Option<FrameRate>, ToolError> {
        let Some(text) = self.frame_rate.as_deref() else {
            return Ok(None);
        };
        if !is_sequence(path) {
            let message = "frame_rate : réservée à une suite d'images, motif %05d.png ou dossier";
            return Err(refused(INVALID_FRAME_RATE, message, "frame_rate"));
        }
        frame_rate(text).map(Some)
    }
}

impl SvarogServer {
    /// L'import de `path`, sa pose si `params` en demande une ; `expected`,
    /// le projet à côté duquel un son généré a été rangé, s'il l'a été.
    pub(super) fn import_checked(
        &self,
        params: &mut ImportParams,
        path: &CheckedPath,
        expected: Option<&Path>,
    ) -> Result<Value, ToolFailure> {
        // Avant le service : `import_media` lance ffprobe sur le chemin, et
        // sonder un fichier hors racine est déjà l'accès que la règle
        // interdit (docs/INGENIERIE.md § 7).
        let rate = params.frame_rate(path.as_path())?;
        let placement = params.placement()?;
        let (report, laid) = {
            let mut service = self.project()?;
            if let Some(expected) = expected
                && service.path().map_err(ToolError::from)? != expected
            {
                return Err(changed().into());
            }
            let report = service
                .import_media_at(path.as_path(), rate)
                .map_err(ToolError::from)?;
            // Sous le verrou de l'import : l'aimant des transitions lit la
            // timeline et la musique (`transition.rs`).
            let laid = placement
                .map(|placement| placement.batch(&report, self.roots(), &mut service))
                .transpose()?;
            (report, laid)
        };
        let mut answer = json!({
            "media_id": text(report.id),
            "info": report::described(&report.info),
            "proxy_scheduled": report.proxy_scheduled,
        });
        if let Some(laid) = laid {
            self.lay(laid, &mut answer)?;
        }
        Ok(answer)
    }

    /// Joue le lot de la pose, et en rend la réponse dans `answer`.
    pub(super) fn lay(&self, laid: Laid, answer: &mut Value) -> Result<(), ToolFailure> {
        // La pose passe par `timeline_edit`, qui reprend le verrou du
        // projet : celui de l'import est rendu avant (`placed.rs`).
        let placed = self.edit_on_behalf(laid.batch)?;
        if let Some(Value::Object(edit)) = placed.structured_content {
            placed::merged(answer, edit);
        }
        if let Some(transitions) = laid.transitions {
            placed::merged(answer, transitions);
        }
        Ok(())
    }
}

/// Le refus d'un import sans source, ou avec deux.
pub(super) fn exclusive(message: &str) -> ToolFailure {
    tool_error(INVALID_PARAMS, message)
        .with_details(json!({ "parameter": "path" }))
        .into()
}

/// Le refus d'un son généré à côté d'un projet fermé depuis, un autre
/// ouvert : il reste rangé à côté du premier.
fn changed() -> ToolError {
    tool_error(
        PROJECT_CHANGED,
        "un autre projet a été ouvert pendant la génération : le son reste rangé à côté du premier",
    )
}
