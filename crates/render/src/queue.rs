//! La file de rendu (SV-080) : plusieurs rendus demandés, un seul à la
//! fois par défaut, N en option.
//!
//! **En mémoire seulement.** La file ne survit pas au redémarrage : ni
//! les tâches en attente, ni les identifiants, ni les issues. Un
//! identifiant ne vaut que le temps du processus, et un redémarrage les
//! rend tous inconnus. Une file par processus, comme le dossier
//! provisoire de l'adaptateur le suppose déjà
//! (`svarog-render-<pid>-<id>`).
//!
//! Elle possède ses fils, un par unité de concurrence, et ce sont des
//! fils `std` : le domaine est synchrone (docs/INGENIERIE.md § 2.2), et
//! [`RenderHandle::wait`](crate::RenderHandle::wait) bloque — appelée
//! depuis une tâche tokio, elle paniquerait. Un fil `std` n'a aucun
//! contexte d'exécuteur, donc la garantie est de construction, pas de
//! discipline. [`RenderQueue::submit`], [`RenderQueue::status`],
//! [`RenderQueue::cancel`] et [`RenderQueue::list`] ne bloquent sur rien :
//! un binaire asynchrone (SV-152) et un gestionnaire de signal (SV-172)
//! peuvent les appeler.
//!
//! **Ce que la file ne possède pas** : l'exécuteur qui fait rendre
//! `wait()`. C'est celui que le binaire a donné à l'adaptateur. Il doit
//! être vivant et piloté pendant tout le rendu ; sa mort ferme le canal
//! de l'issue, que la file consigne alors en `Failed` comme une autre —
//! aucun blocage éternel. Un exécuteur à un seul fil, dont l'unique fil
//! est pris ailleurs, gèle la file en silence, et elle ne peut ni le
//! détecter ni l'éviter : `Arc<dyn Renderer>` ne dit rien de ce qu'il y a
//! derrière.
//!
//! **Un seul verrou**, jamais imbriqué, et trois appels interdits sous
//! lui : `Renderer::start`, `RenderHandle::wait`, `ProgressSink::progress`
//! (`state.rs` dit pourquoi).
//!
//! **Bornes.** Les rendus terminés s'oublient au-delà d'un plafond
//! (`state.rs`, § 4.4 : pas de cache sans plafond) ; la file d'attente,
//! elle, n'est pas bornée — la borner demanderait un refus que personne
//! ne réclame encore. Le découpage d'un rendu en segments parallèles
//! (SV-087) multiplierait sa concurrence par celle de la file.

use std::io;
use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::domain::{Error, RenderEntry, RenderId, RenderJob, RenderStatus};
use crate::port::Renderer;

use self::state::State;

mod observers;
mod state;
mod worker;

#[cfg(test)]
mod tests;

/// Ce que la file et ses fils partagent.
struct Shared {
    /// Le port, jamais l'adaptateur : le binaire construit celui-ci quand
    /// il veut, et la sonde du poste reste hors du démarrage (§ 4.2).
    renderer: Arc<dyn Renderer>,
    state: Mutex<State>,
    /// Réveille un fil garé : une tâche est arrivée, ou la file ferme.
    ready: Condvar,
}

impl Shared {
    /// L'état, verrou empoisonné repris.
    ///
    /// La politique de `speech/src/models.rs`, non celle de
    /// `mcp/src/server.rs` : chaque section critique est une écriture de
    /// champ ou une insertion, rien n'y est laissé à moitié, et tout ce
    /// qui peut paniquer est hors du verrou. Refuser n'aurait d'ailleurs
    /// aucun canal — [`RenderQueue::status`] rend un [`Option`].
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Les rendus demandés, lancés autant à la fois que la concurrence le
/// permet.
///
/// Ne se clone pas : elle se partage en `Arc<RenderQueue>`, pour que son
/// [`Drop`] ne joue qu'une fois.
pub struct RenderQueue {
    shared: Arc<Shared>,
}

impl RenderQueue {
    /// Une file qui lance sur `renderer`, `concurrency` rendus à la fois.
    ///
    /// Démarre ses fils et rend la main : rien n'est sondé, rien n'est lu
    /// sur le poste. `concurrency` est fixée ici — un
    /// [`NonZeroUsize`] refuse zéro au type, sans rabattage silencieux.
    ///
    /// # Errors
    ///
    /// [`Error::Worker`] si le système refuse un fil ; aucun de ceux déjà
    /// démarrés ne reste, et la file n'existe pas.
    pub fn new(renderer: Arc<dyn Renderer>, concurrency: NonZeroUsize) -> Result<Self, Error> {
        let shared = Arc::new(Shared {
            renderer,
            state: Mutex::new(State::new()),
            ready: Condvar::new(),
        });
        if let Err(error) = spawn_workers(&shared, concurrency) {
            // Les fils déjà garés tiennent un `Arc` sur l'état partagé :
            // sans ce signal ils attendraient une tâche que personne ne
            // soumettra jamais.
            stop(&shared);
            return Err(error);
        }
        Ok(Self { shared })
    }

    /// Met `job` en file et le nomme.
    ///
    /// Rend aussitôt : le rendu démarre quand un fil est libre. Rien
    /// n'est dédoublonné — deux fois la même tâche sont deux rendus
    /// (ADR 0007).
    #[must_use]
    pub fn submit(&self, job: RenderJob) -> RenderId {
        let id = self.shared.state().submit(job);
        tracing::debug!(render = id.0, "rendu mis en file");
        self.shared.ready.notify_one();
        id
    }

    /// Où en est le rendu `id`, ou `None`.
    ///
    /// `None` dit « la file ne le connaît pas » : jamais soumis, ou
    /// terminé depuis assez longtemps pour avoir été oublié. Les deux
    /// sont indiscernables.
    #[must_use]
    pub fn status(&self, id: RenderId) -> Option<RenderStatus> {
        self.shared.state().status(id)
    }

    /// Demande l'arrêt du rendu `id` et rend l'état qui en résulte.
    ///
    /// Idempotent : sur un rendu fini ou déjà annulé, rend son état sans
    /// le changer. Un rendu que la file tient encore en attente au moment
    /// de l'appel s'arrête ici, sans qu'aucun processus ne naisse de lui,
    /// et rend `Cancelled`. Un rendu qu'un fil a déjà pris — y compris
    /// pris à l'instant même, avant que le moteur ne soit appelé — rend
    /// `Running` : l'arrêt est une demande, que l'adaptateur honore entre
    /// deux blocs, et un processus peut donc naître puis mourir au
    /// premier sondage. L'état terminal arrive ensuite par le chemin
    /// ordinaire. `None` pour un identifiant que la file ne connaît pas.
    pub fn cancel(&self, id: RenderId) -> Option<RenderStatus> {
        let cancelled = self.shared.state().cancel(id)?;
        if cancelled.before_start {
            // La seule trace d'un rendu que l'adaptateur n'aura jamais vu.
            tracing::info!(render = id.0, "rendu annulé en file");
        }
        Some(cancelled.status)
    }

    /// Tous les rendus connus, par identifiant croissant.
    ///
    /// Une seule prise : la suite rendue est cohérente, et son ordre —
    /// celui des soumissions — ne bouge pas avec les états. C'est tout ce
    /// que la file doit à une pagination par curseur : un ordre total,
    /// stable, et indépendant des états, sans quoi chaque
    /// `Queued -> Running` périmerait toutes les pages en cours. Ce que
    /// SV-152 en fera lui appartient : le curseur de
    /// `mcp/src/tools/timeline/cursor.rs` est privé à son module et son
    /// empreinte compte les éléments, donc une soumission de plus
    /// périmerait la page suivante — la file ne promet pas de le
    /// réutiliser tel quel.
    #[must_use]
    pub fn list(&self) -> Vec<RenderEntry> {
        self.shared.state().snapshot()
    }
}

impl Drop for RenderQueue {
    /// Demande l'arrêt de tout ce qui tourne, et **n'attend pas**.
    ///
    /// Abandonner la file arrête les rendus en cours, sans attendre
    /// qu'ils le soient. Joindre serait l'interblocage franc : un `Drop`
    /// joué sur le fil d'un exécuteur à un seul fil empêcherait la tâche
    /// de suivi d'avancer, donc `wait()` ne rendrait jamais. Le coin
    /// sale : si le processus s'arrête aussitôt après, un fichier partiel
    /// peut survivre — ffmpeg meurt avec lui, mais personne n'efface.
    fn drop(&mut self) {
        stop(&self.shared);
    }
}

/// Démarre un fil par unité de concurrence, chacun nommé.
fn spawn_workers(shared: &Arc<Shared>, concurrency: NonZeroUsize) -> Result<(), Error> {
    for n in 0..concurrency.get() {
        let worker = Arc::clone(shared);
        thread::Builder::new()
            .name(format!("svarog-render-{n}"))
            .spawn(move || worker::run(&worker))
            .map_err(|error| worker_error(&error))?;
    }
    Ok(())
}

/// Ferme la file et demande l'arrêt de ce qui n'est pas fini.
fn stop(shared: &Shared) {
    shared.state().stop_all();
    shared.ready.notify_all();
}

/// Un fil de rendu qui ne se crée pas : le message du système au journal,
/// sa nature dans l'erreur ([`Error`] n'en porte pas, voir
/// `domain/error.rs`).
fn worker_error(source: &io::Error) -> Error {
    tracing::warn!(error = %source, "fil de rendu non créé");
    Error::Worker {
        kind: source.kind(),
    }
}
