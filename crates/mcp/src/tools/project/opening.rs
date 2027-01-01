//! `project_open` sous son délai, sans tenir le projet pendant la lecture
//! (SV-493).
//!
//! Le verrou du fichier et la lecture se font sur un fil de la réserve
//! bloquante, **hors du `Mutex` du projet** : une lecture qui ne rend pas
//! la main n'immobilise qu'elle, et les autres sessions continuent de
//! servir — `no_project` tant que rien n'est ouvert. Le service n'est
//! verrouillé que deux instants : pour refuser un second projet avant de
//! poser un `.lock`, puis pour installer ce qui a été lu
//! (`ProjectService::opening`, `ProjectService::install`).
//!
//! **Le verrou du projet est rendu à l'expiration.** Il vit dans une
//! cellule que l'attente partage avec le fil de lecture : passé le délai,
//! l'attente l'en retire et le laisse tomber, ce qui ferme son descripteur
//! et rend le `flock`, même si le fil reste figé dans la lecture. Un fil
//! qui n'a pas encore posé le verrou quand le délai tombe le trouve
//! abandonné en le posant, et le rend aussitôt. Le fichier `.lock`, vidé,
//! reste à côté du projet, comme après toute fermeture (`io/lock.rs`).
//!
//! **Le ménage du cache des médias générés se fait ici** (SV-518), sur le
//! même fil, sous le verrou du fichier et avant l'installation : aucune
//! session ne peut encore poser ni régler une recette de ce projet, si
//! bien qu'aucune génération n'y range un dossier pendant qu'on retire
//! ceux qu'aucune recette ne cite. L'historique part vide à l'ouverture
//! (ADR 0005) : aucun retour ne réclamera ce qui est effacé.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rmcp::model::CallToolResult;
use svarog_project::{LoadReport, PathGuard, ProjectLock, load, tidy_generated, tidy_nested};

use super::report::open_report;
use crate::error::adapter::timed_out;
use crate::error::{ToolError, ToolFailure};
use crate::recipes::{self, Generators};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;

/// Le nom de l'outil, pour le refus `timeout`.
const OPEN: &str = "project_open";

/// Le verrou du projet, entre le fil qui le prend et l'attente qui peut
/// cesser.
#[derive(Debug, Default)]
struct Cell(Mutex<Hold>);

#[derive(Debug, Default)]
enum Hold {
    /// Le fil n'a pas encore pris le verrou.
    #[default]
    Waiting,
    /// Le verrou est pris, et attend d'être installé.
    Held(ProjectLock),
    /// L'attente a cessé : un verrou posé ici tombe aussitôt.
    Abandoned,
}

impl Cell {
    /// Pose `lock` ; faux si l'attente a déjà cessé, et le verrou est alors
    /// rendu.
    fn hold(&self, lock: ProjectLock) -> bool {
        let mut hold = self.state();
        if matches!(*hold, Hold::Abandoned) {
            return false;
        }
        *hold = Hold::Held(lock);
        true
    }

    /// Le verrou posé, retiré de la cellule.
    fn take(&self) -> Option<ProjectLock> {
        match std::mem::take(&mut *self.state()) {
            Hold::Held(lock) => Some(lock),
            Hold::Waiting | Hold::Abandoned => None,
        }
    }

    /// L'attente cesse : le verrou posé tombe, celui à venir tombera.
    fn abandon(&self) {
        let gone = std::mem::replace(&mut *self.state(), Hold::Abandoned);
        drop(gone);
    }

    // Aucune section critique de la cellule ne panique : un poison ne
    // laisse qu'un état entier.
    fn state(&self) -> MutexGuard<'_, Hold> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SvarogServer {
    /// Ouvre `path`, déjà jugé sous les racines, en au plus le délai
    /// d'ouverture.
    pub(super) async fn opened(&self, path: PathBuf) -> Result<CallToolResult, ToolFailure> {
        let bounds = self.project()?.opening().map_err(ToolError::from)?;
        let limit = self.deadlines().open;
        let cell = Arc::new(Cell::default());
        let work = {
            let (cell, path) = (Arc::clone(&cell), path.clone());
            let generators = self.recipes().generators.clone();
            move || read(&cell, &path, bounds.as_ref(), generators.as_deref())
        };
        let Ok(read) = tokio::time::timeout(limit, off_the_executor(work)).await else {
            cell.abandon();
            tracing::warn!(
                limit_s = limit.as_secs(),
                "ouverture sans réponse : verrou du projet rendu"
            );
            return Err(timed_out(OPEN, limit).into());
        };
        let report = read?;
        let lock = cell
            .take()
            .ok_or_else(|| ToolFailure::from(timed_out(OPEN, limit)))?;
        let mut service = self.project()?;
        let opened = service
            .install(&path, lock, report)
            .map_err(ToolError::from)?;
        // Les blocs imbriqués sans pré-rendu reprennent (SV-525).
        self.nest_again(&mut service);
        Ok(CallToolResult::structured(open_report(&opened)))
    }
}

/// Le verrou de `path` posé dans `cell`, puis le fichier lu, et le cache
/// de ses médias générés débarrassé de ce qu'aucune recette ne cite, celui
/// de ses blocs de ce qu'aucun bloc ne sert (SV-526).
///
/// # Errors
///
/// Ce que la prise du verrou et le chargement refusent ; `timeout` si
/// l'attente a cessé avant que le verrou ne soit posé.
fn read(
    cell: &Cell,
    path: &Path,
    bounds: &dyn PathGuard,
    generators: Option<&dyn Generators>,
) -> Result<LoadReport, ToolError> {
    let lock = ProjectLock::acquire(path)?;
    if !cell.hold(lock) {
        // Personne n'attend plus ce refus : il ne fait qu'arrêter le fil.
        return Err(timed_out(OPEN, Duration::ZERO));
    }
    // Aucun répertoire candidat déclaré : le chargement fouille déjà celui
    // du projet et son `media/` (SV-113).
    let report = load(path, &[], bounds)?;
    let dir = path.parent().unwrap_or(Path::new(""));
    let cited = recipes::cited(generators, &report.project.media, dir);
    let gone = tidy_generated(path, &cited);
    if !gone.is_empty() {
        tracing::info!(count = gone.len(), "dossiers générés sans recette effacés");
    }
    let gone = tidy_nested(path, &kept_renders(&report));
    if !gone.is_empty() {
        tracing::info!(count = gone.len(), "pré-rendus de blocs sans bloc effacés");
    }
    Ok(report)
}

/// Les clés des pré-rendus que les blocs du projet de `report` servent ou
/// demandent (SV-526) : ce que le ménage du cache garde.
fn kept_renders(report: &LoadReport) -> BTreeSet<String> {
    let project = &report.project;
    let settings = project.timeline.settings();
    let index = &project.media;
    index
        .nested_media()
        .flat_map(|(media, nested)| [index.nest_key(media, settings), nested.served.clone()])
        .flatten()
        .collect()
}
