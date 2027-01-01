//! `media_import {recipe: {media_id, cancel: true}}` (SV-513) : arrêter la
//! génération en cours d'un média sans changer sa recette.
//!
//! **Pas un outil de plus** : c'est le bouton « Annuler » de la carte
//! « Généré par … », et l'agent qui a lancé une génération trop longue en
//! a le même besoin. Arrêter, c'est lâcher la tâche de la génération, dont
//! le futur tue le processus de l'extension (`recipes.rs`).
//!
//! **Rien d'autre ne s'écrit.** La recette reste celle qui était en
//! génération : le média sert le fichier d'avant (`stale`), ou aucun
//! (`never_generated`), jusqu'à ce qu'une demande le régénère. Une valeur,
//! une durée, une pose avec l'annulation sont refusées : on ne sait pas si
//! l'appelant voulait l'arrêt ou le réglage.

use serde_json::{Value, json};

use super::super::params::{ImportParams, media_id, refused};
use super::RecipeParams;
use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, ToolFailure, text};
use crate::server::SvarogServer;

impl SvarogServer {
    /// L'arrêt de la génération du média qu'`asked` nomme, et ce que ce
    /// média sert désormais.
    pub(super) fn recipe_cancelled(
        &self,
        params: &ImportParams,
        asked: &RecipeParams,
    ) -> Result<Value, ToolFailure> {
        let extra = !asked.values.is_empty()
            || asked.duration.is_some()
            || asked.extension.is_some()
            || asked.generator.is_some()
            || params.track.is_some();
        if extra {
            let message = "recipe.cancel : rien d'autre que media_id avec l'annulation";
            return Err(refused(INVALID_PARAMS, message, "recipe.cancel").into());
        }
        let id = asked.media_id.as_deref().ok_or_else(|| {
            refused(
                INVALID_PARAMS,
                "recipe.media_id : exigé pour annuler",
                "recipe.media_id",
            )
        })?;
        let id = media_id(id)?;
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let generated = service.media().index().generated(id).cloned();
        drop(service);
        let generated = generated.ok_or_else(|| {
            refused(
                INVALID_PARAMS,
                "recipe.media_id : ce média n'est pas généré",
                "recipe.media_id",
            )
        })?;
        let cancelled = self.recipes().jobs.cancel(id);
        Ok(json!({
            "media_id": text(id),
            "cancelled": cancelled,
            "generated": self.generation_of(id, &generated),
        }))
    }
}
