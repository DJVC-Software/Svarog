//! Les deux opérations des blocs imbriqués : `nest`, `unnest` (SV-525).
//!
//! Rien de la sélection n'est jugé ici : une sélection vide, sans clip
//! vidéo, qui coupe un groupe de liens ou porte une transition, c'est le
//! domaine qui la refuse (`nest_empty`, `nest_no_picture`,
//! `nest_splits_link`, `nest_transition`).

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::ClipId;

use crate::error::adapter::NEST_IN_BATCH;
use crate::error::{ToolError, tool_error};
use crate::tools::ids;

/// Paramètres de `nest`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct NestParams {
    /// Clips à imbriquer, formes décimales de leurs identifiants : sur une
    /// ou plusieurs pistes, un clip vidéo au moins, chaque groupe de liens
    /// entier.
    clip_ids: Vec<String>,
}

/// Paramètres de `unnest`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct UnnestParams {
    /// Le bloc à désimbriquer, forme décimale de son identifiant.
    clip_id: String,
}

impl NestParams {
    /// Les clips à imbriquer, leurs chaînes jugées, dans l'ordre reçu.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le premier identifiant mal écrit.
    pub(in crate::tools::timeline::edit) fn clips(&self) -> Result<Vec<ClipId>, ToolError> {
        self.clip_ids
            .iter()
            .map(|written| ids::read(written, "clip_ids"))
            .collect()
    }
}

impl UnnestParams {
    /// Le bloc à désimbriquer.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le bloc.
    pub(in crate::tools::timeline::edit) fn block(&self) -> Result<ClipId, ToolError> {
        ids::read(&self.clip_id, "clip_id")
    }
}

/// Le refus de `nest` ou `unnest` dans un lot.
pub(in crate::tools::timeline::edit) fn in_batch() -> ToolError {
    tool_error(
        NEST_IN_BATCH,
        "nest et unnest se jouent seuls, hors d'un lot : le contenu d'un bloc vit dans la \
         médiathèque, à côté de la timeline",
    )
}
