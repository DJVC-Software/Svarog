//! Ce que `timeline_inspect` rend, ce qu'il refuse, et ce qu'une page
//! pèse.
//!
//! La plupart des tests appellent [`inspect`] sur une timeline de
//! référence, sans projet ni serveur : ce qu'ils mesurent est la réponse
//! elle-même, et le critère du ticket est sa taille. Le câblage — l'outil
//! publié, le projet ouvert, le refus sans projet — passe par une session
//! réelle (`session`), comme ce qu'une fenêtre de montage dessine
//! (`drawn`), dont l'état se pose par le domaine du projet ouvert, et comme
//! le rang d'historique que le résumé porte (`rank`).

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{Error, Marker, MarkerColor, Timecode, Timeline, fixtures};

use crate::error::ToolError;
use crate::testing::TestResult;

use super::inspect;
use super::params::{InspectParams, Query};
use super::rank::Rank;

mod advice;
mod budget;
mod chapters;
mod checks;
mod contract;
mod drawn;
mod filters;
mod forecast;
mod forecast_opening;
mod framing;
mod mastered;
mod paging;
mod paired;
mod provenance;
mod rank;
mod reading;
mod refusals;
mod session;
mod subject;
mod zone;

/// Le rang d'un projet qu'aucune écriture n'a touché depuis son ouverture :
/// celui sous lequel une timeline de référence se lit sans éditeur.
const UNTOUCHED: Rank = Rank {
    position: 0,
    redo_position: 0,
    undo: None,
    redo: None,
};

/// Les paramètres jugés, désérialisés comme le protocole les livrerait :
/// `deny_unknown_fields` et les valeurs par défaut du schéma y passent.
fn query(arguments: Value) -> Result<Query, Box<dyn StdError>> {
    Ok(serde_json::from_value::<InspectParams>(arguments)?.query()?)
}

/// La réponse de l'outil sur `timeline`.
fn page(timeline: &Timeline, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let mut query = query(arguments)?;
    query.resolve(timeline)?;
    Ok(inspect(timeline, &UNTOUCHED, &query)?)
}

/// Le refus d'un appel dont on sait qu'il refuse, qu'il vienne des
/// paramètres ou de l'outil.
fn refusal(timeline: &Timeline, arguments: Value) -> Result<ToolError, Box<dyn StdError>> {
    let mut query = match serde_json::from_value::<InspectParams>(arguments)?.query() {
        Ok(query) => query,
        Err(refusal) => return Ok(refusal),
    };
    if let Err(refusal) = query.resolve(timeline) {
        return Ok(refusal);
    }
    match inspect(timeline, &UNTOUCHED, &query) {
        Ok(response) => Err(format!("refus attendu, réponse rendue : {response}").into()),
        Err(refusal) => Ok(refusal),
    }
}

/// Les identifiants des clips d'une page, dans l'ordre.
fn clip_ids(page: &Value) -> Vec<String> {
    ids(page, "clips")
}

/// Les identifiants des calques d'une page, dans l'ordre.
fn layer_ids(page: &Value) -> Vec<String> {
    ids(page, "layers")
}

/// Les identifiants de la liste `list` d'une page, dans l'ordre.
fn ids(page: &Value, list: &str) -> Vec<String> {
    page[list]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["id"].as_str().map(str::to_owned))
        .collect()
}

/// [`fixtures::multitrack`] et deux marqueurs, dont les identifiants
/// viennent du générateur de la timeline.
///
/// Aucune fixture du domaine n'en porte : les marqueurs se posent ici, par
/// l'écriture du domaine, pour que l'outil ait à en rendre.
fn annotated() -> Result<Timeline, Error> {
    let mut timeline = fixtures::multitrack()?;
    let posed = [
        (1, "Voix à revoir", MarkerColor::Red, Some("Souffle")),
        (4, "Fin", MarkerColor::White, None),
    ];
    for (at, label, color, note) in posed {
        let marker = Marker {
            id: timeline.fresh()?,
            at: Timecode::new(at, 1)?,
            label: label.to_owned(),
            color,
            note: note.map(str::to_owned),
        };
        timeline.markers_mut().insert(marker)?;
    }
    Ok(timeline)
}
