//! La prise du projet, et ce qu'elle dit aux autres sessions en le rendant
//! (SV-276).
//!
//! Chaque outil prend le projet par [`SvarogServer::project`] et le tient
//! le temps de son appel : c'est donc là, et nulle part dans les outils,
//! que se voit ce qu'un appel a changé. La révision de [`ProjectService`]
//! est lue à la prise et au rendu ; si elle a bougé, les abonnés des autres
//! sessions sont réveillés. Un appel refusé sans rien écrire, une
//! opération qui aboutit sans rien changer, une lecture, une sauvegarde ne
//! la font pas bouger, et ne réveillent personne ; une écriture refusée
//! après avoir écrit, si.

use std::ops::{Deref, DerefMut};
use std::sync::MutexGuard;

use rmcp::model::ErrorData;
use svarog_project::ProjectService;

use super::SvarogServer;
use crate::error::ToolFailure;
use crate::notify::Slot;

impl SvarogServer {
    /// Le service du projet, verrouillé le temps d'un appel.
    ///
    /// # Errors
    ///
    /// [`ToolFailure::Broken`] si le verrou est empoisonné : ce n'est pas un
    /// refus que l'agent corrigerait en changeant son appel, mais une
    /// défaillance du serveur, que l'ADR 0007 range en `-32603`.
    pub(crate) fn project(&self) -> Result<Held<'_>, ToolFailure> {
        let guard = self.project.lock().map_err(|poison| {
            // Le `PoisonError` porte la garde : la reprendre servirait un
            // service dont un appel est mort au milieu d'une écriture, et
            // dont personne ne sait plus ce qu'il tient.
            let _ = poison;
            ToolFailure::Broken(ErrorData::internal_error(
                "le verrou du projet est empoisonné",
                None,
            ))
        })?;
        Ok(Held::new(guard, &self.slot))
    }
}

/// Le service du projet, verrouillé, et ce qu'il faudra dire en le
/// rendant.
pub(crate) struct Held<'a> {
    // Écrite avant `change` : les champs tombent dans l'ordre où ils sont
    // écrits, si bien que le verrou du projet est rendu avant le réveil.
    // Le registre des abonnés se prend donc hors de lui, et ce que coûte le
    // réveil ne s'ajoute pas au temps où les autres appels attendent le
    // projet : `a_wake_waiting_for_the_registry_keeps_nobody_out_of_the_project`
    // (`server/tests/held.rs`) tombe sous l'ordre inverse.
    guard: MutexGuard<'a, ProjectService>,
    change: Change<'a>,
}

/// Les deux révisions d'un appel, et la place de sa session.
struct Change<'a> {
    slot: &'a Slot,
    before: u64,
    after: u64,
}

impl<'a> Held<'a> {
    /// Le service que `guard` tient, pris par la session de `slot`.
    fn new(guard: MutexGuard<'a, ProjectService>, slot: &'a Slot) -> Self {
        let before = guard.revision();
        Self {
            guard,
            change: Change {
                slot,
                before,
                after: before,
            },
        }
    }
}

impl Deref for Held<'_> {
    type Target = ProjectService;

    fn deref(&self) -> &ProjectService {
        &self.guard
    }
}

impl DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut ProjectService {
        &mut self.guard
    }
}

// La révision se lit tant que le verrou est tenu ; la garde le rend
// ensuite, puis `Change` réveille (l'ordre des champs, plus haut).
impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.change.after = self.guard.revision();
    }
}

impl Drop for Change<'_> {
    fn drop(&mut self) {
        if self.after != self.before {
            self.slot.touched();
        }
    }
}
