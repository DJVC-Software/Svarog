//! La file sur un moteur sans processus : aucun ffmpeg, aucun fichier,
//! aucune fixture à produire, et rien qui dorme.
//!
//! Le moteur d'ici note chaque lancement dans un canal et ne rend l'issue
//! d'un rendu que lorsque le test la lui donne : l'ordre des lancements
//! est donc un rendez-vous, pas une horloge. Ce qui demande un vrai
//! processus — le critère d'acceptation lu au journal — est dans
//! `tests/queue.rs`.
//!
//! La concurrence ne se lit nulle part — c'est une entrée, et la file n'a
//! aucun accesseur qui la rende. Elle s'observe donc par ses effets, dans
//! les deux sens : combien de rendus partent à la fois, et lesquels
//! restent `Queued` pendant ce temps. `scheduling.rs` la tient à 1 et
//! à 2 ; sans les deux, ignorer le paramètre ne se verrait pas.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use svarog_media::MediaIndex;
use svarog_timeline::{Timecode, fixtures};

use crate::domain::{OutputPreset, Percent, Progress, RenderOutput, RenderResult};
use crate::port::{Cancel, Launch, ProgressSink, RenderHandle};

use super::*;

mod cancellation;
mod retention;
mod scheduling;

type TestResult = Result<(), Box<dyn StdError>>;
type Outcome = Result<RenderResult, Error>;
/// Ce qu'un test tient : la file, le moteur qu'elle appelle, et les
/// lancements que celui-ci note.
type Fixture = (Arc<Engine>, Receiver<RenderId>, RenderQueue);

/// L'attente d'un événement qui doit arriver : large, parce que
/// l'attendre n'est pas le mesurer.
const RENDEZVOUS: Duration = Duration::from_secs(10);

/// Ce qu'on laisse passer avant de conclure que rien ne démarrera.
///
/// Seule preuve d'absence de ces tests, et seul réglage temporel : trois
/// ordres de grandeur au-dessus du réveil d'un fil déjà garé sur la
/// `Condvar`.
const QUIET: Duration = Duration::from_millis(500);

/// La sortie dont le nom fait refuser le lancement.
const REFUSED: &str = "refuse.mp4";

/// Un moteur sans processus : `start` note le lancement, puis rend une
/// poignée dont l'attente bloque jusqu'à ce que le test donne l'issue.
struct Engine {
    started: Mutex<Sender<RenderId>>,
    live: Mutex<HashMap<RenderId, Live>>,
}

/// De quoi piloter un rendu lancé, depuis le test.
struct Live {
    outcome: Sender<Outcome>,
    sink: Arc<dyn ProgressSink>,
    cancel: Arc<dyn Cancel>,
}

impl Engine {
    /// Le moteur, et les lancements qu'il notera, dans l'ordre.
    fn new() -> (Arc<Self>, Receiver<RenderId>) {
        let (started, launched) = mpsc::channel();
        let engine = Self {
            started: Mutex::new(started),
            live: Mutex::new(HashMap::new()),
        };
        (Arc::new(engine), launched)
    }

    /// Note le lancement : de quoi le piloter d'abord, le rendez-vous
    /// ensuite, pour que le test qui reçoit l'identifiant puisse agir.
    fn register(&self, id: RenderId, live: Live) {
        if let Ok(mut known) = self.live.lock() {
            known.insert(id, live);
        }
        if let Ok(started) = self.started.lock() {
            // Plus personne n'écoute : le test est fini.
            let _ = started.send(id);
        }
    }

    /// Rend l'issue `outcome` au rendu `id`, qui l'attend.
    fn finish(&self, id: RenderId, outcome: Outcome) -> TestResult {
        let known = self.live.lock().map_err(|error| error.to_string())?;
        let live = known.get(&id).ok_or("rendu jamais lancé")?;
        live.outcome
            .send(outcome)
            .map_err(|_| "personne n'attend cette issue")?;
        Ok(())
    }

    /// Pousse `progress` dans le puits du rendu `id`.
    fn push(&self, id: RenderId, progress: Progress) -> TestResult {
        let known = self.live.lock().map_err(|error| error.to_string())?;
        known
            .get(&id)
            .ok_or("rendu jamais lancé")?
            .sink
            .progress(progress);
        Ok(())
    }

    /// `true` si l'arrêt du rendu `id` a été demandé au moteur.
    fn asked_to_stop(&self, id: RenderId) -> Result<bool, Box<dyn StdError>> {
        let known = self.live.lock().map_err(|error| error.to_string())?;
        Ok(known
            .get(&id)
            .ok_or("rendu jamais lancé")?
            .cancel
            .is_cancelled())
    }
}

impl Renderer for Engine {
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error> {
        let id = launch.id;
        let (outcome, awaited) = mpsc::channel();
        // Un refus se note comme un lancement : c'est bien le moteur
        // qu'on a appelé, et le test compte ses appels.
        self.register(
            id,
            Live {
                outcome,
                sink: launch.sink,
                cancel: launch.cancel,
            },
        );
        if refused(&launch.job) {
            return Err(Error::EmptyGraph);
        }
        Ok(RenderHandle::new(move || {
            awaited.recv().unwrap_or(Err(Error::Follow {
                kind: io::ErrorKind::Interrupted,
            }))
        }))
    }
}

/// La sortie que `start` doit refuser, reconnue à son nom : le test la
/// choisit à la soumission, quand l'identifiant n'existe pas encore.
fn refused(job: &RenderJob) -> bool {
    job.output
        .path
        .file_name()
        .is_some_and(|name| name == REFUSED)
}

/// Une file de `concurrency` fils sur un moteur neuf.
fn queue(concurrency: usize) -> Result<Fixture, Box<dyn StdError>> {
    let (engine, launched) = Engine::new();
    let workers = NonZeroUsize::new(concurrency).ok_or("une file a au moins un fil")?;
    let queue = RenderQueue::new(Arc::clone(&engine) as _, workers)?;
    Ok((engine, launched, queue))
}

/// Une tâche qui écrit `name`.
fn job(name: &str) -> Result<RenderJob, Box<dyn StdError>> {
    let output = RenderOutput {
        path: PathBuf::from(name),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: crate::Fit::Exact,
    };
    let job = RenderJob::new(
        Arc::new(fixtures::simple_cut()?),
        Arc::new(MediaIndex::default()),
        output,
        None,
    )?;
    Ok(job)
}

/// L'issue d'un rendu qui a écrit `name`.
fn done(name: &str) -> Result<RenderResult, Box<dyn StdError>> {
    Ok(RenderResult {
        path: PathBuf::from(name),
        duration: Timecode::new(5, 1)?,
        elapsed: Duration::from_millis(1),
    })
}

/// Un bloc de progression à `percent`.
fn block(percent: u8) -> Result<Progress, Box<dyn StdError>> {
    Ok(Progress {
        frame: u64::from(percent),
        fps: None,
        out_time: Timecode::new(i64::from(percent), 20)?,
        percent: Some(Percent::new(percent)?),
        speed: None,
    })
}

/// Attend que le rendu `id` soit dans un état terminal, et le rend.
///
/// L'échéance est dans le test, jamais dans la file : la file ne sait pas
/// attendre, et ne doit pas apprendre.
fn terminal(queue: &RenderQueue, id: RenderId) -> Result<RenderStatus, Box<dyn StdError>> {
    let deadline = Instant::now() + RENDEZVOUS;
    while Instant::now() < deadline {
        match queue.status(id) {
            Some(status) if status.is_terminal() => return Ok(status),
            _ => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    Err(format!("le rendu {id:?} n'a pas fini").into())
}

/// La file se partage entre fils : le serveur MCP la tiendra en `Arc`
/// derrière son routeur d'outils (SV-152), et un gestionnaire de signal
/// l'atteindra depuis un autre fil (SV-172). La propriété se perd au
/// premier champ qui ne la porte pas, et elle se perd en silence.
#[test]
fn the_queue_crosses_threads() {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<RenderQueue>();
}
