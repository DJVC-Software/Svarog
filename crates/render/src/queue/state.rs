//! L'état de la file, et les sections critiques qui le changent.
//!
//! Un seul verrou le protège (`queue.rs`), et trois appels sont interdits
//! sous lui : `Renderer::start`, `RenderHandle::wait` et
//! `ProgressSink::progress`. Ce n'est pas de la prudence : le puits de la
//! file prend ce même verrou, qui n'est pas réentrant, et rien
//! n'interdit à un adaptateur de pousser un bloc depuis `start` — le
//! double de `port.rs` le fait. Les fonctions d'ici sont donc courtes,
//! sans entrée-sortie, et ne rappellent jamais le port.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::domain::{Progress, RenderEntry, RenderId, RenderJob, RenderStatus};

use super::observers::Flag;

/// Combien de rendus terminés la file garde.
///
/// Un plafond parce qu'un serveur vit des heures (docs/INGENIERIE.md
/// § 4.4 : pas de cache sans plafond), et celui-là parce que SV-091
/// gardera les journaux des cinquante derniers rendus : un identifiant
/// encore listé a encore son journal.
const KEPT: usize = 50;

/// Ce que la file sait de ses rendus.
pub(super) struct State {
    /// Le prochain identifiant ; le premier vaut 1.
    next: u64,
    entries: BTreeMap<RenderId, Entry>,
    /// Les rendus qui attendent leur tour, dans l'ordre de soumission.
    pending: VecDeque<RenderId>,
    /// Les rendus terminés, dans l'ordre où ils le sont devenus — et non
    /// dans celui des identifiants : au-delà de la concurrence 1 les deux
    /// diffèrent, et évincer par identifiant oublierait l'issue qu'on
    /// vient d'écrire dès qu'un rendu long finit après des courts.
    finished: VecDeque<RenderId>,
    stopping: bool,
}

/// La place d'un rendu dans la file.
struct Entry {
    status: RenderStatus,
    /// La tâche, tant qu'elle attend. `None` dès qu'un fil l'a prise, ou
    /// qu'elle a été annulée avant d'être prise : c'est cette présence,
    /// et elle seule, qui dit qu'un rendu n'a pas encore démarré.
    job: Option<RenderJob>,
    cancel: Arc<Flag>,
}

/// Une tâche prise par un fil, prête à être lancée.
pub(super) struct Claimed {
    pub(super) id: RenderId,
    pub(super) job: RenderJob,
    pub(super) cancel: Arc<Flag>,
}

/// Ce qu'une demande d'arrêt a fait.
pub(super) struct Cancellation {
    /// L'état qui en résulte.
    pub(super) status: RenderStatus,
    /// `true` si elle a retiré la tâche avant tout lancement.
    pub(super) before_start: bool,
}

impl State {
    pub(super) const fn new() -> Self {
        Self {
            next: 1,
            entries: BTreeMap::new(),
            pending: VecDeque::new(),
            finished: VecDeque::new(),
            stopping: false,
        }
    }

    /// Note `job` et lui donne son nom.
    pub(super) fn submit(&mut self, job: RenderJob) -> RenderId {
        let id = RenderId(self.next);
        // Croissant et sans trou : l'ordre de la liste est celui des
        // soumissions, ce dont le curseur de SV-152 a besoin.
        self.next += 1;
        self.entries.insert(
            id,
            Entry {
                status: RenderStatus::Queued,
                job: Some(job),
                cancel: Arc::new(Flag::new()),
            },
        );
        self.pending.push_back(id);
        id
    }

    /// La prochaine tâche à lancer, prise et passée en `Running`.
    ///
    /// Saute ce qui n'attend plus : une tâche annulée pendant son attente
    /// reste dans la file d'attente, et c'est ici qu'elle en sort — un
    /// seul chemin, sans parcours et sans fenêtre.
    pub(super) fn claim(&mut self) -> Option<Claimed> {
        while let Some(id) = self.pending.pop_front() {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            let Some(job) = entry.job.take() else {
                continue;
            };
            entry.status = RenderStatus::Running(None);
            return Some(Claimed {
                id,
                job,
                cancel: Arc::clone(&entry.cancel),
            });
        }
        None
    }

    /// Le dernier bloc reçu, s'il vient d'un rendu qui tourne encore.
    pub(super) fn progress(&mut self, id: RenderId, progress: Progress) {
        if let Some(entry) = self.entries.get_mut(&id) {
            // Un bras plutôt qu'une garde : le port promet qu'aucun bloc
            // ne suit l'issue, mais la file ne fait pas reposer sa
            // cohérence sur la discipline d'un adaptateur tiers.
            if let RenderStatus::Running(last) = &mut entry.status {
                *last = Some(progress);
            }
        }
    }

    /// L'issue d'un rendu, qu'il faudra pouvoir relire plusieurs fois.
    pub(super) fn record(&mut self, id: RenderId, status: RenderStatus) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.status = status;
            self.finished.push_back(id);
        }
        self.forget_oldest();
    }

    /// Arme l'arrêt du rendu `id`, et le retire de la file d'attente s'il
    /// n'a pas encore démarré.
    pub(super) fn cancel(&mut self, id: RenderId) -> Option<Cancellation> {
        let entry = self.entries.get_mut(&id)?;
        entry.cancel.arm();
        // L'adaptateur ne consulte l'annulation qu'entre deux blocs de
        // progression : lui passer un drapeau déjà armé lancerait ffmpeg
        // quand même. C'est donc ici que s'arrête ce qui n'a pas démarré.
        let before_start = entry.job.take().is_some();
        if before_start {
            entry.status = RenderStatus::Cancelled;
        }
        let status = entry.status.clone();
        if before_start {
            // Terminal sans être passé par un fil : c'est le second
            // chemin par lequel un rendu entre dans la rétention.
            self.finished.push_back(id);
            self.forget_oldest();
        }
        Some(Cancellation {
            status,
            before_start,
        })
    }

    /// Où en est le rendu `id`, ou `None` s'il est inconnu ou oublié.
    pub(super) fn status(&self, id: RenderId) -> Option<RenderStatus> {
        self.entries.get(&id).map(|entry| entry.status.clone())
    }

    /// Tous les rendus connus, par identifiant croissant.
    pub(super) fn snapshot(&self) -> Vec<RenderEntry> {
        self.entries
            .iter()
            .map(|(id, entry)| RenderEntry {
                id: *id,
                status: entry.status.clone(),
            })
            .collect()
    }

    /// Ferme la file et demande l'arrêt de ce qui n'est pas fini.
    pub(super) fn stop_all(&mut self) {
        self.stopping = true;
        for entry in self.entries.values() {
            if !entry.status.is_terminal() {
                entry.cancel.arm();
            }
        }
    }

    /// `true` quand la file ne prendra plus rien.
    pub(super) const fn stopping(&self) -> bool {
        self.stopping
    }

    /// Oublie les rendus terminés depuis le plus longtemps, au-delà de
    /// [`KEPT`].
    ///
    /// Le plus ancien est celui qui a fini le premier, non celui qui
    /// porte le plus petit identifiant : un rendu long soumis avant des
    /// courts finit après eux, et l'évincer à l'instant où son issue est
    /// écrite rendrait `None` pour un rendu réussi.
    ///
    /// Ce qui attend ou tourne ne s'oublie jamais : la file répond de ce
    /// qu'elle tient encore.
    fn forget_oldest(&mut self) {
        while self.finished.len() > KEPT {
            let Some(oldest) = self.finished.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }
}
