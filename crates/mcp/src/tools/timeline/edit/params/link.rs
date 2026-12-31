//! Les deux opérations des groupes de liens : `link`, `unlink` (SV-272).
//!
//! Rien du groupe n'est jugé ici : moins de deux clips distincts, un clip
//! déjà lié, deux clips sur la même piste, c'est le domaine qui les refuse
//! (`too_few_members`, `already_linked`, `same_track_link`), sous
//! `command`. Le schéma ne publie donc pas de `minItems` : il ferait
//! refuser une liste d'un clip par le routeur, en `invalid_params`, là où
//! le domaine dit déjà pourquoi.

use rmcp::schemars;
use serde::Deserialize;

use crate::error::ToolError;
use crate::tools::ids;

use super::Op;

/// Paramètres de `link`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct LinkParams {
    /// Clips liés, formes décimales de leurs identifiants : deux au moins,
    /// chacun sur une piste à lui, aucun déjà dans un groupe.
    clip_ids: Vec<String>,
}

/// Paramètres de `unlink`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct UnlinkParams {
    /// Clip qui quitte son groupe, forme décimale de son identifiant.
    clip_id: String,
}

impl LinkParams {
    /// Les clips à lier, leurs chaînes jugées, dans l'ordre reçu.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le premier identifiant mal écrit.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let clips = self
            .clip_ids
            .iter()
            .map(|written| ids::read(written, "clip_ids"))
            .collect::<Result<_, _>>()?;
        Ok(Op::Link(clips))
    }
}

impl UnlinkParams {
    /// Le clip à délier.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le clip.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::Unlink(ids::read(&self.clip_id, "clip_id")?))
    }
}
