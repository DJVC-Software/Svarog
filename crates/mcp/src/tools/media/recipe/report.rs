//! Ce que `media_import {recipe}` et `media_info` disent d'un média
//! généré (SV-512) : sa recette, et où en est sa génération.
//!
//! **Un état, en un mot** : `ready` (le fichier de la recette est servi),
//! `generating` (avec `progress`, de 0 à 1), `failed` (avec `reason` ; le
//! fichier d'avant reste servi s'il y en a un), `never_generated` (aucun
//! fichier encore : l'export le refuse), `stale` (un fichier d'une autre
//! recette est servi, et rien ne le régénère). `regenerable` dit si
//! l'extension est là pour le refaire, et `title` le nom de son
//! générateur ; sinon `unavailable` dit pourquoi. En cours, `elapsed` dit
//! depuis combien de secondes, de quoi estimer ce qui reste (SV-513).

use std::path::Path;

use serde_json::{Value, json};
use svarog_media::generated::{Generated, Recipe};
use svarog_timeline::MediaId;

use super::launch::State;
use crate::recipes::{Offer, Status};
use crate::server::SvarogServer;

/// Le générateur d'un média généré, ou pourquoi il n'est pas offert, et
/// le dossier du projet, contre lequel ses fichiers d'entrée relatifs se
/// lisent (SV-518).
#[derive(Clone, Copy)]
pub(in crate::tools) struct Offered<'a> {
    /// Le générateur cherché.
    pub(in crate::tools) offer: &'a Result<Offer, String>,
    /// Le dossier du projet.
    pub(in crate::tools) dir: &'a Path,
}

impl Offered<'_> {
    /// La clé de `recipe`, si son générateur est là pour la calculer.
    fn key(self, recipe: &Recipe) -> Option<String> {
        let offer = self.offer.as_ref().ok()?;
        recipe.key(&offer.spec, &offer.version, self.dir).ok()
    }
}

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
        let offer = self.offered(&generated.recipe);
        let dir = self
            .project()
            .map(|service| super::folder(&service))
            .unwrap_or_default();
        self.generation_with(
            id,
            generated,
            Offered {
                offer: &offer,
                dir: &dir,
            },
        )
    }

    /// Le générateur que `recipe` nomme, ou pourquoi il n'est pas offert.
    pub(in crate::tools) fn offered(&self, recipe: &Recipe) -> Result<Offer, String> {
        self.recipes().generators.as_ref().map_or_else(
            || Err("ce serveur ne génère pas de médias".to_owned()),
            |generators| generators.offer(&recipe.extension, &recipe.generator),
        )
    }

    /// Ce que l'on dit du média généré `id`, son générateur déjà cherché
    /// et le dossier de son projet : `offered`. Le catalogue cherche une fois chaque générateur, quel
    /// que soit le nombre de ses médias (`catalog.rs`).
    pub(in crate::tools) fn generation_with(
        &self,
        id: MediaId,
        generated: &Generated,
        offered: Offered<'_>,
    ) -> Value {
        let mut said = recipe_of(&generated.recipe);
        let key = offered.key(&generated.recipe);
        let offered = offered.offer;
        let state = match (self.recipes().jobs.status(id), &generated.served) {
            (
                Some(Status::Generating {
                    progress, elapsed, ..
                }),
                _,
            ) => {
                said["progress"] = json!(progress);
                said["elapsed"] = json!(elapsed.as_secs_f64());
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
        match offered {
            Ok(offer) => said["title"] = json!(offer.spec.title),
            Err(reason) => said["unavailable"] = json!(reason),
        }
        said
    }
}
