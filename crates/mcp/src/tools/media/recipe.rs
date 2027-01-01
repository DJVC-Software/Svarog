//! `media_import {recipe}` (SV-512, ADR 0021) : poser un média généré, ou
//! régler celui qu'on a posé, puis le faire générer en arrière-plan.
//!
//! **Pas un outil de plus.** Le catalogue est arrêté à trente noms (ADR
//! 0007) : poser une recette, c'est importer un média dont le fichier
//! n'existe pas encore, et la régler, c'est en importer une autre version.
//! L'appel garde la pose sur `track` à `at` que `media_import` sait faire.
//!
//! **Les valeurs sont jugées contre le manifeste** de l'extension que la
//! fenêtre a activée, avant toute écriture : une valeur hors bornes est
//! refusée, son paramètre nommé dans `details.parameter`. Un fichier
//! d'entrée est jugé sous les racines autorisées, comme tout chemin de
//! l'agent (§ 7) : sa clé de cache en lit le contenu.
//!
//! **La réponse n'attend pas la génération** (`launch.rs`) : elle dit où
//! elle en est, et `media_info` le redit ensuite.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::ImportReport;
use svarog_media::MediaInfo;
use svarog_media::generated::{Asked, ParamKind, Recipe, ValueError};
use svarog_project::ProjectService;
use svarog_timeline::MediaId;

use super::params::{ImportParams, media_id, refused};
use super::placed::{Laid, Placement};
use crate::error::adapter::{GENERATOR_UNAVAILABLE, INVALID_PARAMS, NO_GENERATOR};
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::recipes::{Generators, Offer};
use crate::server::SvarogServer;
use crate::tools::paths::{self, ToolPath};

use rmcp::schemars;

mod cancel;
pub(super) mod launch;
pub(in crate::tools) mod report;

/// Une recette à poser, ou à régler.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RecipeParams {
    /// Le média généré à régler, tel que `media_import` l'a rendu ;
    /// absent pour poser une recette neuve.
    #[serde(default)]
    pub(super) media_id: Option<String>,
    /// L'extension qui génère, par son nom ; exigée pour une recette
    /// neuve.
    #[serde(default)]
    pub(super) extension: Option<String>,
    /// Le générateur de l'extension, par son identifiant ; exigé pour une
    /// recette neuve.
    #[serde(default)]
    pub(super) generator: Option<String>,
    /// Les valeurs, sous le nom de leur paramètre ; un paramètre absent
    /// garde sa valeur, ou son défaut pour une recette neuve.
    #[serde(default)]
    pub(super) values: Map<String, Value>,
    /// La durée du média, en secondes décimales (`"6.5"`) ; celle du
    /// générateur, ou de la recette réglée, sans elle.
    #[serde(default)]
    pub(super) duration: Option<String>,
    /// Vrai pour arrêter la génération en cours de `media_id` sans rien
    /// changer à sa recette (SV-513) : le média garde le fichier qu'il
    /// sert, et rien d'autre ne s'écrit.
    #[serde(default)]
    pub(super) cancel: bool,
}

impl SvarogServer {
    /// La recette que `asked` pose ou règle, sa pose si `params` en
    /// demande une, et ce que sa génération en dit.
    fn recipe_imported(
        &self,
        params: &mut ImportParams,
        asked: RecipeParams,
    ) -> Result<Value, ToolFailure> {
        let generators = self.generators()?;
        let tuned = asked.media_id.as_deref().map(media_id).transpose()?;
        let (extension, generator, before) = self.named(&asked, tuned)?;
        let offer = generators
            .offer(&extension, &generator)
            .map_err(|reason| unavailable(&extension, reason))?;
        let wanted = Asked {
            values: asked.values,
            duration: asked.duration,
        };
        let recipe = match &before {
            Some(before) => offer.spec.retune(before, &wanted),
            None => offer.spec.recipe(&extension, &wanted),
        }
        .map_err(|error| value_refused(&error))?;
        let recipe = self.admitted(&recipe, &offer)?;
        let placement = params.placement()?;
        if placement.is_some() && tuned.is_some() {
            let message = "track : une recette réglée garde ses clips ; la poser avec une neuve";
            return Err(refused(INVALID_PARAMS, message, "track").into());
        }
        let (id, laid) = self.recorded(tuned, &recipe, placement)?;
        let state = self.regenerate(id, &offer)?;
        let mut answer = json!({
            "media_id": text(id),
            "generated": report::described(&recipe, &state, true),
        });
        if let Some(laid) = laid {
            self.lay(laid, &mut answer)?;
        }
        Ok(answer)
    }

    /// Les générateurs que le binaire a câblés, ou le refus d'un serveur
    /// qui n'en a pas.
    fn generators(&self) -> Result<Arc<dyn Generators>, ToolError> {
        self.recipes()
            .generators
            .clone()
            .ok_or_else(|| tool_error(NO_GENERATOR, "ce serveur ne génère pas de médias"))
    }

    /// La recette posée ou réglée sous le verrou du projet, et sa pose si
    /// `placement` en demande une.
    fn recorded(
        &self,
        tuned: Option<MediaId>,
        recipe: &Recipe,
        placement: Option<Placement>,
    ) -> Result<(MediaId, Option<Laid>), ToolFailure> {
        let mut service = self.project()?;
        let id = match tuned {
            Some(id) => {
                service
                    .retune_recipe(id, recipe.clone())
                    .map_err(ToolError::from)?;
                id
            }
            None => service
                .pose_recipe(recipe.clone())
                .map_err(ToolError::from)?,
        };
        let report = promised(id, recipe);
        let laid = placement
            .map(|placement| placement.batch(&report, self.roots(), &mut service))
            .transpose()?;
        Ok((id, laid))
    }

    /// Ce que `media_import` répond quand `params` porte une recette ;
    /// `None` sans elle. Une recette exclut `path` et `generate`.
    pub(super) fn recipe_asked(
        &self,
        params: &mut ImportParams,
    ) -> Option<Result<Value, ToolFailure>> {
        let recipe = params.recipe.take()?;
        if params.path.is_some() || params.generate.is_some() {
            let refusal = super::import::exclusive("path, generate et recipe : l'un des trois");
            return Some(Err(refusal));
        }
        if recipe.cancel {
            return Some(self.recipe_cancelled(params, &recipe));
        }
        Some(self.recipe_imported(params, recipe))
    }

    /// L'extension et le générateur que la demande nomme, et la recette
    /// d'avant si elle en règle une.
    fn named(
        &self,
        asked: &RecipeParams,
        tuned: Option<MediaId>,
    ) -> Result<(String, String, Option<Recipe>), ToolFailure> {
        let Some(id) = tuned else {
            let extension = asked
                .extension
                .clone()
                .ok_or_else(|| missing("extension"))?;
            let generator = asked
                .generator
                .clone()
                .ok_or_else(|| missing("generator"))?;
            return Ok((extension, generator, None));
        };
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let before = service.media().index().generated(id).ok_or_else(|| {
            refused(
                INVALID_PARAMS,
                "recipe.media_id : ce média n'est pas généré",
                "recipe.media_id",
            )
        })?;
        let recipe = before.recipe.clone();
        let other = |given: &Option<String>, kept: &str| given.as_ref().is_some_and(|g| g != kept);
        if other(&asked.extension, &recipe.extension) || other(&asked.generator, &recipe.generator)
        {
            let message = "recipe : une recette réglée garde son extension et son générateur";
            return Err(refused(INVALID_PARAMS, message, "recipe.generator").into());
        }
        Ok((
            recipe.extension.clone(),
            recipe.generator.clone(),
            Some(recipe),
        ))
    }

    /// `recipe`, ses fichiers d'entrée sous le dossier du projet écrits
    /// relatifs à lui (SV-518) ; ou le refus d'un fichier hors des
    /// racines, un fichier relatif l'étant au dossier du projet.
    fn admitted(&self, recipe: &Recipe, offer: &Offer) -> Result<Recipe, ToolFailure> {
        let dir = folder(&*self.project()?);
        let files = offer
            .spec
            .params
            .iter()
            .filter(|param| matches!(param.kind, ParamKind::File { .. }))
            .filter(|param| recipe.values.get(&param.name).is_some_and(Value::is_string));
        for (param, path) in files.zip(recipe.inputs(&offer.spec, &dir)) {
            let name = format!("recipe.values.{}", param.name);
            let path = ToolPath::from(path.as_path());
            paths::checked(&path, self.roots(), "recipe.values")
                .map_err(|error| error.with_details(json!({ "parameter": name })))?;
        }
        Ok(recipe.anchored(&offer.spec, &dir))
    }
}

/// Le dossier du projet que `service` tient, contre lequel les fichiers
/// d'entrée relatifs d'une recette se lisent (SV-518) ; vide sans projet.
pub(in crate::tools) fn folder(service: &ProjectService) -> PathBuf {
    service
        .path()
        .ok()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Le rapport d'import d'un média qui n'a pas encore de fichier : ce que
/// la pose sur une piste lit, l'identifiant et la durée de la recette.
fn promised(id: MediaId, recipe: &Recipe) -> ImportReport {
    ImportReport {
        id,
        info: MediaInfo {
            container: "generated".to_owned(),
            duration: recipe.duration,
            streams: Vec::new(),
            sequence: None,
        },
        proxy_scheduled: false,
    }
}

fn missing(field: &str) -> ToolError {
    let name = format!("recipe.{field}");
    refused(
        INVALID_PARAMS,
        format!("{name} : exigé pour poser une recette neuve"),
        &name,
    )
}

fn unavailable(extension: &str, reason: String) -> ToolError {
    tool_error(GENERATOR_UNAVAILABLE, reason).with_details(json!({ "extension": extension }))
}

fn value_refused(error: &ValueError) -> ToolError {
    let parameter = if error.param == "duration" {
        "recipe.duration".to_owned()
    } else {
        format!("recipe.values.{}", error.param)
    };
    refused(INVALID_PARAMS, error.to_string(), &parameter)
}
