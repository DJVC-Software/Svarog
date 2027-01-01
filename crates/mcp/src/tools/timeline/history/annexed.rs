//! Ce qu'un retour ou une reprise remet hors de la timeline (SV-513) : la
//! recette d'un média généré, que `media_import {recipe}` avait posée ou
//! réglée. Défaire une pose retire le média et arrête sa génération ; la
//! refaire le repose, avec le fichier que sa clé a dans le cache (SV-518).
//!
//! **Revenir ne régénère pas.** La recette d'avant a déjà son fichier dans
//! le cache du projet, sous sa clé : il est adopté tel quel, comme une
//! valeur remise à ce qu'elle était (`media/recipe/launch.rs`), et la
//! génération de la recette quittée s'arrête. Seule une recette dont le
//! dossier a disparu se régénère.
//!
//! **Le contenu d'un bloc se remet de même** (SV-526) : le pas d'un geste
//! fait dans un bloc garde son contenu d'avant et d'après. Remis, le bloc
//! se pré-rend de nouveau, ou adopte aussitôt le fichier que sa clé a
//! encore dans le cache.
//!
//! **Un générateur absent ne fait pas refuser le retour** : la recette est
//! remise, et le média sert l'ancien fichier, que `media_info` dit
//! `stale` ; il se régénérera quand l'extension reviendra.

use svarog_timeline::MediaId;

use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;

impl SvarogServer {
    /// Remet chaque recette et chaque contenu de bloc d'`annexes`, dans
    /// l'ordre du parcours, puis fait servir à chaque média le fichier de
    /// sa recette, et relance les pré-rendus des blocs.
    ///
    /// # Errors
    ///
    /// Ce que le projet refuse d'une recette à remettre : une note
    /// illisible, un média qui n'est plus généré, la sauvegarde
    /// automatique.
    pub(super) fn annexed(&self, annexes: &[String]) -> Result<(), ToolFailure> {
        if annexes.is_empty() {
            return Ok(());
        }
        let media = self.restored(annexes)?;
        for id in media {
            let recipe = {
                let Ok(service) = self.project() else {
                    continue;
                };
                service
                    .media()
                    .index()
                    .generated(id)
                    .map(|known| known.recipe.clone())
            };
            let Some(recipe) = recipe else {
                // Une pose défaite : sa génération n'a plus de média où
                // atterrir.
                self.recipes().jobs.cancel(id);
                continue;
            };
            if let Ok(offer) = self.offered(&recipe) {
                // Un fichier qui ne se sert pas laisse la recette remise et
                // l'ancien fichier servi : `media_info` le dit.
                let _ = self.regenerate(id, &offer);
            }
        }
        Ok(())
    }

    /// Remet chaque note d'`annexes`, contenu de bloc ou recette, et
    /// relance les pré-rendus si un bloc a changé ; rend les médias dont
    /// la recette est remise.
    fn restored(&self, annexes: &[String]) -> Result<Vec<MediaId>, ToolFailure> {
        let mut media = Vec::with_capacity(annexes.len());
        let mut service = self.project()?;
        let mut blocks = false;
        for note in annexes {
            if service
                .restore_nest(note)
                .map_err(ToolError::from)?
                .is_some()
            {
                blocks = true;
                continue;
            }
            media.push(service.restore_recipe(note).map_err(ToolError::from)?);
        }
        if blocks {
            self.nest_again(&mut service);
        }
        Ok(media)
    }
}
