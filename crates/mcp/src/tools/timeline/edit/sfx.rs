//! La réécriture d'`add_sfx` avant la lecture de l'appel (SV-476) : le
//! fichier est choisi dans la bibliothèque, copié à côté du projet, et
//! l'appel devient un `overwrite` de ce fichier — seul, ou à son rang dans
//! un lot, ce qui garde les rangs de `snapped` et des refus.
//!
//! **Sous la garde des racines, comme une voix.** Le dossier `bruitages/`
//! est jugé avant toute écriture ; le chemin de la copie passe ensuite par
//! l'import des chemins, qui le juge de nouveau.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::adapter::{INVALID_PARAMS, PATH_OUTSIDE_ROOTS, SFX_UNAVAILABLE};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::server::SvarogServer;
use crate::sfx::{self, DIR, SfxLibrary};

use super::params::SFX_TRACK as TRACK;
use super::params::{AddSfxParams, EditParams, failed, trackless};

/// Où ranger les bruitages posés, et si la piste « Bruitages » existe.
struct Shelf<'s> {
    library: &'s SfxLibrary,
    dir: PathBuf,
    track_exists: bool,
}

impl Shelf<'_> {
    /// Le fichier de `sfx`, choisi puis copié à côté du projet.
    fn copy(&self, sfx: &AddSfxParams) -> Result<PathBuf, ToolError> {
        let file = self.library.pick(sfx.name(), sfx.variant(), sfx.at())?;
        sfx::copied(&file, sfx.name(), &self.dir)
    }
}

impl SvarogServer {
    /// `params`, ses `add_sfx` écrits comme ce que `timeline_edit` sait
    /// lire ; tout autre appel tel quel.
    ///
    /// # Errors
    ///
    /// `sfx_unavailable` sans bibliothèque câblée ; `unknown_sfx` d'un nom
    /// inconnu ; `path_outside_roots` si `bruitages/` sort des racines ;
    /// dans un lot, `batch_failed` à son rang, et ce que le projet refuse
    /// s'il n'est pas ouvert.
    pub(super) fn sfx_rewritten(&self, params: EditParams) -> Result<EditParams, ToolFailure> {
        match params {
            EditParams::AddSfx(sfx) => {
                let room = self.sfx_shelf()?;
                let copy = room.copy(&sfx)?;
                Ok(sfx.rewritten(&copy, room.track_exists)?)
            }
            EditParams::Batch(mut batch) => {
                if !batch.written_mut().iter().any(is_sfx) {
                    return Ok(EditParams::Batch(batch));
                }
                let room = self.sfx_shelf()?;
                for (index, written) in batch.written_mut().iter_mut().enumerate() {
                    if is_sfx(written) {
                        let rewritten = in_batch(&room, written)
                            .map_err(|why| failed(index, "add_sfx", &why))?;
                        *written = rewritten;
                    }
                }
                Ok(EditParams::Batch(batch))
            }
            other => Ok(other),
        }
    }

    /// La bibliothèque, le dossier `bruitages/` du projet, jugé, et si la
    /// piste « Bruitages » existe.
    fn sfx_shelf(&self) -> Result<Shelf<'_>, ToolFailure> {
        let library = self.sfx().ok_or_else(|| {
            tool_error(
                SFX_UNAVAILABLE,
                "ce serveur n'a pas de bibliothèque de bruitages",
            )
        })?;
        let (project, track_exists) = {
            let service = self.project()?;
            let project = service.path().map_err(ToolError::from)?.to_path_buf();
            let timeline = service.editor().map_err(ToolError::from)?.timeline();
            (
                project,
                timeline.tracks().iter().any(|track| track.name == TRACK),
            )
        };
        let dir = project.parent().unwrap_or(Path::new("")).join(DIR);
        if !self.roots().admits(&dir) {
            tracing::debug!(dir = %dir.display(), "bruitages hors des racines");
            let outside = "bruitages : hors des racines autorisées";
            return Err(tool_error(PATH_OUTSIDE_ROOTS, outside).into());
        }
        Ok(Shelf {
            library,
            dir,
            track_exists,
        })
    }
}

type Written = serde_json::Map<String, Value>;

fn is_sfx(written: &Written) -> bool {
    written.get("op").and_then(Value::as_str) == Some("add_sfx")
}

/// L'élément `written`, un `add_sfx`, devenu l'`overwrite` de son fichier.
fn in_batch(shelf: &Shelf<'_>, written: &Written) -> Result<Written, ToolError> {
    // `op` est la balise de l'appel, pas un champ d'`add_sfx`.
    let mut fields = written.clone();
    fields.remove("op");
    let sfx: AddSfxParams = serde_json::from_value(Value::Object(fields))
        .map_err(|why| tool_error(INVALID_PARAMS, format!("paramètres hors schéma : {why}")))?;
    if !shelf.track_exists {
        return Err(trackless());
    }
    let copy = shelf.copy(&sfx)?;
    sfx.overwrite(&copy)
}
