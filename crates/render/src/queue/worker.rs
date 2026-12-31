//! Ce que fait un fil de la file : prendre la tête, lancer, attendre
//! l'issue, la consigner, recommencer.
//!
//! C'est ici, et nulle part ailleurs, qu'on bloque : un fil `std` n'a
//! aucun contexte d'exécuteur, donc
//! [`RenderHandle::wait`](crate::RenderHandle::wait) y rend la main sans
//! paniquer. Le nombre de ces fils est la concurrence de la file : le
//! deuxième rendu n'a pas de processus tant que le premier tient le seul
//! fil.
//!
//! **Aucune garde de déroulement autour du port, et ce qu'elle coûte.**
//! [`Renderer`](crate::Renderer) est un trait public : un moteur tiers
//! qui panique dans `start` ou dans l'attente emporte le fil avec lui.
//! La file n'en meurt pas, mais elle perd une unité de concurrence pour
//! la vie du processus ; l'entrée reste `Running` à jamais, donc `status`
//! et `list` la rapportent en cours alors qu'aucun processus ne la porte
//! et que `cancel` ne rendra plus que `Running` ; à concurrence 1, tout
//! ce qui suit reste `Queued` définitivement. Le rattraper demanderait un
//! `catch_unwind` et une variante d'erreur que personne ne lit encore
//! (`crates/mcp/src/error/render.rs` n'existe pas) : le risque est
//! accepté, et consigné dans le journal des tickets. Le seul moteur
//! livré, `ffmpeg.rs`, n'a ni `unwrap` ni `expect`.

use std::sync::{Arc, PoisonError};

use crate::domain::{Error, RenderId, RenderResult, RenderStatus};
use crate::port::Launch;

use super::Shared;
use super::observers::Sink;
use super::state::Claimed;

/// Lance ce que la file lui donne, jusqu'à ce qu'elle ferme.
pub(super) fn run(shared: &Arc<Shared>) {
    while let Some(claimed) = next(shared) {
        execute(shared, claimed);
    }
}

/// Se gare jusqu'à ce qu'une tâche arrive ; `None` quand la file ferme.
fn next(shared: &Shared) -> Option<Claimed> {
    let mut state = shared.state();
    loop {
        if state.stopping() {
            return None;
        }
        if let Some(claimed) = state.claim() {
            return Some(claimed);
        }
        state = shared
            .ready
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// Lance `claimed`, attend son issue, et la consigne.
///
/// Rien n'est appelé sous le verrou : ni `start`, qui compile et écrit
/// des fichiers, ni `wait`, qui bloque jusqu'à la fin du rendu.
fn execute(shared: &Arc<Shared>, claimed: Claimed) {
    let Claimed { id, job, cancel } = claimed;
    let launch = Launch {
        id,
        job,
        sink: Arc::new(Sink::new(Arc::downgrade(shared), id)),
        cancel,
    };
    let outcome = match shared.renderer.start(launch) {
        // Un refus au lancement — timeline qui ne compile pas, ffmpeg qui
        // ne démarre pas — finit le rendu sans finir le fil.
        Err(error) => Err(error),
        Ok(handle) => handle.wait(),
    };
    record(shared, id, outcome);
}

/// L'issue dans la file, et une ligne pour le dire.
///
/// L'état part au journal sous le nom que le domaine lui donne
/// ([`RenderStatus::name`]), celui-là même que l'agent lira (ADR 0007) :
/// le service ne renomme rien.
fn record(shared: &Shared, id: RenderId, outcome: Result<RenderResult, Error>) {
    let status = match outcome {
        Ok(result) => RenderStatus::Done(result),
        // Annulé n'est pas échoué : la CLI (SV-172) sort en 4 quand on
        // l'interrompt, en 3 quand elle échoue.
        Err(Error::Cancelled) => RenderStatus::Cancelled,
        Err(error) => RenderStatus::Failed(error),
    };
    let state = status.name();
    shared.state().record(id, status);
    // La seule trace de la fin d'un rendu annulé en cours : l'adaptateur
    // n'écrit rien en `info` sur ce chemin-là.
    tracing::info!(render = id.0, state, "rendu fini en file");
}
