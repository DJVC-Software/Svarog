//! Les générations en cours et celles qui ont échoué, par média (SV-512),
//! que toutes les sessions du serveur partagent.
//!
//! **Une génération par média.** En lancer une neuve pour un média en
//! arrête la précédente (ADR 0021, point 3) : la valeur d'avant n'est plus
//! celle qu'on veut. Et deux générations au plus tournent à la fois, sur
//! tout le serveur : un générateur Blender tient un poste à lui seul.
//!
//! **Une fin n'écrit que si elle est encore attendue.** Une génération
//! arrêtée peut finir de rendre la main après qu'une autre a pris sa
//! place : sa clé n'est plus celle qu'on attend, et ce qu'elle dit est
//! ignoré.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use svarog_timeline::MediaId;
use tokio::sync::Semaphore;
use tokio::task::AbortHandle;

/// Combien de générations tournent à la fois.
const AT_ONCE: usize = 2;

/// Où en est la génération d'un média.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    /// En cours, à cette fraction.
    Generating {
        /// La clé de la recette en génération.
        key: String,
        /// De 0 à 1.
        progress: f32,
        /// Depuis quand elle est lancée, l'attente de son tour comprise :
        /// la fenêtre en estime ce qui reste (SV-513).
        elapsed: Duration,
    },
    /// Elle a échoué ; le fichier d'avant reste servi.
    Failed {
        /// La clé de la recette qui a échoué.
        key: String,
        /// Pourquoi, en clair.
        reason: String,
    },
}

enum State {
    Running {
        key: String,
        progress: Arc<AtomicU32>,
        abort: AbortHandle,
        started: Instant,
    },
    Failed {
        key: String,
        reason: String,
    },
}

/// Les générations du serveur.
pub(crate) struct Jobs {
    states: Mutex<BTreeMap<MediaId, State>>,
    permits: Arc<Semaphore>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            states: Mutex::default(),
            permits: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }
}

impl Jobs {
    /// Où en est la génération de `id` ; `None` si rien ne tourne ni n'a
    /// échoué.
    pub(crate) fn status(&self, id: MediaId) -> Option<Status> {
        let states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        states.get(&id).map(|state| match state {
            State::Running {
                key,
                progress,
                started,
                ..
            } => Status::Generating {
                key: key.clone(),
                progress: f32::from_bits(progress.load(Ordering::Relaxed)),
                elapsed: started.elapsed(),
            },
            State::Failed { key, reason } => Status::Failed {
                key: key.clone(),
                reason: reason.clone(),
            },
        })
    }

    /// Les tours de génération : deux à la fois.
    pub(crate) fn permits(&self) -> Arc<Semaphore> {
        Arc::clone(&self.permits)
    }

    /// Lance par `start` la génération de `id` sous `key` et la retient,
    /// à la progression que `start` rend ; celle d'avant, s'il y en avait
    /// une, est arrêtée.
    ///
    /// `start` tourne verrou tenu : la tâche qu'il lance ne peut pas dire
    /// sa fin avant d'être retenue. Lancée puis retenue en deux temps, une
    /// tâche finie aussitôt (une analyse sans libvidstab) restait « en
    /// cours » pour toujours (SV-547).
    pub(crate) fn launch(
        &self,
        id: MediaId,
        key: String,
        start: impl FnOnce() -> (Arc<AtomicU32>, AbortHandle),
    ) {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        let (progress, abort) = start();
        let before = states.insert(
            id,
            State::Running {
                key,
                progress,
                abort,
                started: Instant::now(),
            },
        );
        if let Some(State::Running { abort, .. }) = before {
            abort.abort();
        }
    }

    /// Arrête la génération de `id`, s'il y en a une, et oublie son échec.
    /// Vrai si une génération tournait.
    pub(crate) fn cancel(&self, id: MediaId) -> bool {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        match states.remove(&id) {
            Some(State::Running { abort, .. }) => {
                abort.abort();
                true
            }
            Some(State::Failed { .. }) | None => false,
        }
    }

    /// Arrête ce qui tourne pour `id` et retient `reason` pour sa clé :
    /// une analyse annulée (SV-522) ne se relance pas d'elle-même, seule
    /// une demande explicite la reprend. `None` si rien ne tournait.
    pub(crate) fn halt(&self, id: MediaId, reason: &str) -> Option<String> {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(State::Running { key, abort, .. }) = states.remove(&id) else {
            return None;
        };
        abort.abort();
        let reason = reason.to_owned();
        states.insert(
            id,
            State::Failed {
                key: key.clone(),
                reason,
            },
        );
        Some(key)
    }

    /// La fin de la génération de `id` sous `key` : réussie (`None`) ou
    /// non. Rien ne change si une autre génération a pris sa place.
    pub(crate) fn finish(&self, id: MediaId, key: &str, failure: Option<String>) {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        let expected =
            matches!(states.get(&id), Some(State::Running { key: running, .. }) if running == key);
        if !expected {
            return;
        }
        match failure {
            Some(reason) => {
                states.insert(
                    id,
                    State::Failed {
                        key: key.to_owned(),
                        reason,
                    },
                );
            }
            None => {
                states.remove(&id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
