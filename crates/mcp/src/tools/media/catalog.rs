//! Le catalogue des médias du projet ouvert : `media_list`, page après
//! page, et la ressource du projet, d'un tenant (SV-156).
//!
//! **Un média généré y est, même jamais généré** (SV-513). Il n'a pas
//! encore d'entrée dans l'index, mais il a son identifiant et la durée de
//! sa recette, et un clip le cite déjà : la fenêtre le montre dans la
//! liste des médias, l'y choisit et l'y glisse. Sa ligne porte
//! `generated`, sa recette et son état, ce que `media_info` en dit : la
//! fenêtre en tire la carte « Généré par … » et suit la progression en
//! relisant le projet, sans un appel par média.
//!
//! `media_list {generated: true}` ne garde que ces lignes-là (SV-518) :
//! ce que l'agent relit pour savoir où en sont ses recettes, sans tourner
//! les pages de tout le catalogue.
//!
//! **Le contenu d'un bloc ne part que sur demande** (SV-526) : la
//! ressource du projet le porte toujours, pour que la fenêtre ouvre un
//! bloc sans rien redemander ; `media_list` seulement sous
//! `nested_content`, parce qu'il pèse des tokens que l'agent n'a pas
//! toujours à lire.
//!
//! **Un générateur se cherche une fois par catalogue**, quel que soit le
//! nombre de ses médias : l'hôte relit le dossier des extensions à chaque
//! demande (`svarog_review::GeneratorHost`), et la fenêtre relit le
//! projet chaque seconde tant qu'une génération tourne.

use std::collections::{BTreeMap, HashMap};

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use svarog_project::ProjectService;
use svarog_timeline::MediaId;

use super::params::{ListParams, refused};
use super::recipe::report::Offered;
use super::{report, structured};
use crate::error::adapter::{INVALID_CURSOR, INVALID_PARAMS};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::recipes::Offer;
use crate::server::SvarogServer;

/// Tout le catalogue du projet que `service` tient, une ligne de
/// `media_list` par média, par identifiant croissant et sans page : ce
/// que la ressource du projet porte (SV-156), dans la forme que la
/// fenêtre de montage lit déjà.
pub(crate) fn catalog(server: &SvarogServer, service: &ProjectService) -> Vec<Value> {
    server
        .rows(service, true)
        .into_iter()
        .map(|(_, row)| row)
        .collect()
}

impl SvarogServer {
    /// `media_list` : une page du catalogue, et de quoi lire la suivante.
    pub(super) fn media_list(
        &self,
        Parameters(params): Parameters<ListParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        if params.library.is_some() {
            if params.generated {
                return Err(refused(
                    INVALID_PARAMS,
                    "generated : les bruitages ne sont pas générés par une recette",
                    "generated",
                )
                .into());
            }
            return Ok(structured(self.sfx_listing()?)?);
        }
        let page = params.page()?;
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let mut rows = self.rows(&service, params.nested_content);
        if params.generated {
            rows.retain(|(_, row)| row.get("generated").is_some());
        }
        // Un curseur dont le média n'est plus là est périmé : l'état a
        // changé depuis, et reprendre après un média retiré sauterait la
        // ligne suivante sans que rien ne le dise (ADR 0007).
        if let Some(last) = page.after
            && !rows.iter().any(|(id, _)| *id == last)
        {
            return Err(stale_cursor().into());
        }
        Ok(structured(report::listing(rows.into_iter(), &page))?)
    }

    /// Chaque média du projet et sa ligne, par identifiant croissant : ceux
    /// de l'index, puis les recettes qui n'ont pas encore de fichier, chaque
    /// média généré portant sa recette et son état, chaque bloc son
    /// contenu si `contents`.
    fn rows(&self, service: &ProjectService, contents: bool) -> Vec<(MediaId, Value)> {
        let media = service.media();
        let mut rows: BTreeMap<MediaId, Value> = media
            .list()
            .map(|(id, entry)| (id, report::listed(id, entry)))
            .collect();
        let dir = super::recipe::folder(service);
        let mut offers: HashMap<(String, String), Result<Offer, String>> = HashMap::new();
        for (id, generated) in media.index().generated_media() {
            let recipe = &generated.recipe;
            let named = (recipe.extension.clone(), recipe.generator.clone());
            let offered = offers.entry(named).or_insert_with(|| self.offered(recipe));
            let offered = Offered {
                offer: offered,
                dir: &dir,
            };
            let said = self.generation_with(id, generated, offered);
            let row = rows
                .entry(id)
                .or_insert_with(|| report::promised(id, recipe.duration));
            row["generated"] = said;
        }
        // Les blocs imbriqués, sous leur nom (SV-525).
        self.nest_rows(service, &mut rows, contents);
        // Où en sont les analyses des clips stabilisés (SV-522).
        for (id, analyses) in self.analyses(service) {
            if let Some(row) = rows.get_mut(&id) {
                row["stabilization"] = Value::Array(analyses);
            }
        }
        rows.into_iter().collect()
    }

    /// La ligne de chaque bloc de `service` dans `rows`, sous son nom, son
    /// état, et son contenu si `contents`.
    fn nest_rows(
        &self,
        service: &ProjectService,
        rows: &mut BTreeMap<MediaId, Value>,
        contents: bool,
    ) {
        let index = service.media().index();
        for said in self.nests_said(service) {
            let row = rows
                .entry(said.media)
                .or_insert_with(|| report::promised(said.media, said.duration));
            row["file_name"] = Value::String(said.name);
            row["nested"] = said.line;
            if let Some(nested) = index.nested(said.media).filter(|_| contents) {
                // Un contenu relu du fichier se réécrit toujours.
                row["nested"]["content"] = serde_json::to_value(&nested.nest).unwrap_or_default();
            }
        }
    }
}

/// Le refus d'un curseur qui ne désigne plus rien.
fn stale_cursor() -> ToolError {
    tool_error(
        INVALID_CURSOR,
        "cursor : le média où reprendre n'est plus dans l'index",
    )
    .with_details(json!({ "parameter": "cursor" }))
}
