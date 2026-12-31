//! `media_list {library: "sfx"}` (SV-476) : les bruitages que `add_sfx`
//! pose, par nom, chacun avec ses variantes dans l'ordre où `variant` les
//! compte. La bibliothèque est remplie au premier appel, comme à la
//! première pose.
//!
//! **Pas un outil de plus.** Le catalogue de l'ADR 0007 est fermé : la
//! bibliothèque est une autre liste de médias, celle qu'on peut poser.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::adapter::SFX_UNAVAILABLE;
use crate::error::{ToolError, tool_error};
use crate::server::SvarogServer;

/// La bibliothèque que `media_list` lit au lieu du projet.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Library {
    /// Les bruitages de `timeline_edit {op: "add_sfx"}`.
    Sfx,
}

impl SvarogServer {
    /// Les noms de la bibliothèque, leurs variantes et son dossier.
    ///
    /// # Errors
    ///
    /// `sfx_unavailable` sans bibliothèque câblée, ou si elle ne se
    /// remplit pas.
    pub(super) fn sfx_listing(&self) -> Result<Value, ToolError> {
        let library = self.sfx().ok_or_else(|| {
            tool_error(
                SFX_UNAVAILABLE,
                "ce serveur n'a pas de bibliothèque de bruitages",
            )
        })?;
        let sounds: Vec<Value> = library
            .sounds()?
            .iter()
            .map(|sound| {
                let files = sound.variants.iter().filter_map(|path| path.file_name());
                let files: Vec<String> = files.map(|f| f.to_string_lossy().into_owned()).collect();
                json!({ "name": sound.name, "variants": files.len(), "files": files })
            })
            .collect();
        Ok(json!({ "dir": library.dir().to_string_lossy(), "sounds": sounds }))
    }
}
