//! L'import des chemins d'un appel de `timeline_edit` (SV-430), sous la
//! même garde du projet que l'opération qui suit.
//!
//! Chaque chemin passe la porte des racines (SV-164) puis
//! [`ProjectService::import_media`], comme par `media_import` : un contenu
//! déjà indexé garde son identifiant et n'est pas réencodé. Un même chemin
//! écrit deux fois dans un lot ne se sonde qu'une fois.

use std::collections::BTreeMap;
use std::path::PathBuf;

use svarog_project::ProjectService;

use crate::error::{ToolError, text};
use crate::roots::Roots;
use crate::tools::paths;

use super::params::EditParams;

/// Importe les chemins de `params` dans le projet de `service`, et les y
/// remplace par les médias rendus.
///
/// # Errors
///
/// `path_outside_roots` d'un chemin hors racines, avant tout accès ; ce
/// que l'import refuse ; dans un lot, enveloppés par `batch_failed`.
pub(super) fn paths(
    params: &mut EditParams,
    service: &mut ProjectService,
    roots: &Roots,
) -> Result<(), ToolError> {
    let mut seen: BTreeMap<PathBuf, String> = BTreeMap::new();
    params.import_paths(&mut |path, parameter| {
        let checked = paths::checked(path, roots, parameter)?;
        if let Some(media) = seen.get(checked.as_path()) {
            return Ok(media.clone());
        }
        let report = service
            .import_media(checked.as_path())
            .map_err(ToolError::from)?;
        let media = text(report.id).as_str().unwrap_or_default().to_owned();
        seen.insert(checked.into_path(), media.clone());
        Ok(media)
    })
}
