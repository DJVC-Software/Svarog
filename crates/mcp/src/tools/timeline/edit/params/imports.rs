//! Les chemins d'un appel, importés avant qu'il ne se lise (SV-430).
//!
//! `source.path` désigne un média par son fichier, que l'appel n'a pas
//! importé. L'outil l'importe d'abord, comme `media_import`, puis réécrit
//! la source avec l'identifiant rendu : la lecture de l'appel, ensuite, ne
//! voit qu'un `media_id`, et ses règles ne changent pas.
//!
//! **Un lot s'importe en entier avant de se lire**, opération par
//! opération. Un lot refusé ensuite garde ses médias importés, comme un
//! `media_import` suivi d'un refus : l'index n'est pas dans l'historique.

use serde_json::{Map, Value};

use crate::error::ToolError;
use crate::tools::paths::ToolPath;

use super::EditParams;
use super::batch::failed;

/// Ce qui importe un fichier et rend son identifiant, en chaîne décimale.
type Import<'a> = dyn FnMut(&ToolPath, &'static str) -> Result<String, ToolError> + 'a;

impl EditParams {
    /// Vrai si l'appel porte un chemin à importer.
    pub(in crate::tools::timeline::edit) fn has_paths(&self) -> bool {
        match self {
            Self::Insert(params) => params.source().path_to_import().is_some(),
            Self::Overwrite(params) => params.source().path_to_import().is_some(),
            Self::Batch(params) => params.ops().iter().any(|op| written_path(op).is_some()),
            _ => false,
        }
    }

    /// Importe chaque chemin de l'appel par `import`, et le remplace par le
    /// média rendu.
    ///
    /// # Errors
    ///
    /// Ce qu'`import` refuse ; dans un lot, `batch_failed` qui l'enveloppe
    /// au rang de l'opération.
    pub(in crate::tools::timeline::edit) fn import_paths(
        &mut self,
        import: &mut Import<'_>,
    ) -> Result<(), ToolError> {
        let source = match self {
            Self::Insert(params) => params.source_mut(),
            Self::Overwrite(params) => params.source_mut(),
            Self::Batch(params) => return import_batch(params.ops_mut(), import),
            _ => return Ok(()),
        };
        if let Some(path) = source.path_to_import() {
            let media = import(path, "source.path")?;
            source.imported(media);
        }
        Ok(())
    }
}

/// Importe le chemin de chaque opération d'un lot qui en porte un.
fn import_batch(ops: &mut [Map<String, Value>], import: &mut Import<'_>) -> Result<(), ToolError> {
    for (index, op) in ops.iter_mut().enumerate() {
        let Some(path) = written_path(op) else {
            continue;
        };
        let media = import(&path, "source.path").map_err(|why| {
            let name = op.get("op").and_then(Value::as_str).unwrap_or_default();
            failed(index, name, &why)
        })?;
        if let Some(Value::Object(source)) = op.get_mut("source") {
            source.remove("path");
            source.insert("media_id".to_owned(), Value::String(media));
        }
    }
    Ok(())
}

/// Le chemin qu'une opération d'un lot écrit seul dans sa source ; rien
/// pour une source qui porte aussi `media_id`, que la lecture refusera, ni
/// pour un chemin qui n'est pas une chaîne, que le schéma refusera.
fn written_path(op: &Map<String, Value>) -> Option<ToolPath> {
    let source = op.get("source")?.as_object()?;
    if source.contains_key("media_id") {
        return None;
    }
    serde_json::from_value(source.get("path")?.clone()).ok()
}
