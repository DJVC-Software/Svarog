//! Ce que `media_import {recipe}` et `media_info` disent d'un média
//! généré (SV-512) : sa recette, et où en est sa génération.
//!
//! **Un état, en un mot** : `ready` (le fichier de la recette est servi),
//! `generating` (avec `progress`, de 0 à 1), `failed` (avec `reason` ; le
//! fichier d'avant reste servi s'il y en a un), `never_generated` (aucun
//! fichier encore : l'export le refuse), `stale` (un fichier d'une autre
//! recette est servi, et rien ne le régénère). `regenerable` dit si
//! l'extension est là pour le refaire ; sinon `unavailable` dit pourquoi.

use serde_json::{Value, json};
use svarog_media::generated::{Generated, Recipe};
use svarog_timeline::MediaId;

use super::launch::State;
use crate::recipes::Status;
use crate::server::SvarogServer;

/// La recette et l'état que la pose ou le réglage vient de lancer.
pub(in crate::tools) fn described(recipe: &Recipe, state: &State, regenerable: bool) -> Value {
    let mut said = recipe_of(recipe);
    let (word, extra) = match state {
        State::Ready => ("ready", None),
        State::Generating(progress) => ("generating", Some(("progress", json!(progress)))),
    };
    said["state"] = json!(word);
    if let Some((name, value)) = extra {
        said[name] = value;
    }
    said["regenerable"] = json!(regenerable);
    said
}

fn recipe_of(recipe: &Recipe) -> Value {
    json!({
        "extension": recipe.extension,
        "generator": recipe.generator,
        "output": recipe.output,
        "values": recipe.values,
        "duration": recipe.duration,
        "duration_display": recipe.duration.to_string(),
        "frame_rate": recipe.frame_rate,
        "size": [recipe.width, recipe.height],
    })
}

impl SvarogServer {
    /// Ce que `media_info` dit du média généré `id`, sans rien lancer.
    pub(in crate::tools) fn generation_of(&self, id: MediaId, generated: &Generated) -> Value {
        let mut said = recipe_of(&generated.recipe);
        let recipes = self.recipes();
        let offered = recipes.generators.as_ref().map_or_else(
            || Err("ce serveur ne génère pas de médias".to_owned()),
            |generators| generators.offer(&generated.recipe.extension, &generated.recipe.generator),
        );
        let key = offered
            .as_ref()
            .ok()
            .and_then(|offer| generated.recipe.key(&offer.spec, &offer.version).ok());
        let state = match (recipes.jobs.status(id), &generated.served) {
            (Some(Status::Generating { progress, .. }), _) => {
                said["progress"] = json!(progress);
                "generating"
            }
            (Some(Status::Failed { reason, .. }), _) => {
                said["reason"] = json!(reason);
                "failed"
            }
            (None, None) => "never_generated",
            (None, Some(served)) if key.as_ref().is_none_or(|key| key == served) => "ready",
            (None, Some(_)) => "stale",
        };
        said["state"] = json!(state);
        said["regenerable"] = json!(offered.is_ok());
        if let Err(reason) = offered {
            said["unavailable"] = json!(reason);
        }
        said
    }
}
