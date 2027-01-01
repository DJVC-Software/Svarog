//! Le suivi d'un rendu lancé : lire la progression, répondre à
//! l'annulation, rendre l'issue, et ne rien laisser derrière.
//!
//! ffmpeg écrit ses blocs `clé=valeur` sur stderr (`-progress pipe:2`,
//! `command.rs`), que [`ProgressParser`] relit morceau par morceau — le
//! tuyau coupe où il veut — et dont chaque bloc part dans le
//! [`ProgressSink`] de l'appelant. Les mêmes octets alimentent la fenêtre
//! de lignes que le journal montrera si le rendu échoue (`tail.rs`).
//!
//! L'annulation s'interroge entre deux blocs, comme le port le promet, et
//! au plus tard toutes les [`POLL`] : un ffmpeg qui n'écrit rien —
//! ouverture d'une source lente, encodeur matériel qui s'initialise — ne
//! doit pas retarder l'arrêt. Arrêté, échoué ou annulé, le rendu efface
//! la sortie partielle et le `.srt` qu'il avait livré ; le dossier
//! provisoire part avec [`Prepared`], quand la tâche tombe.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use svarog_platform::process::{Followed, remove_released};
use svarog_timeline::Timecode;
use tokio::io::AsyncReadExt;
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::domain::{Error, RenderId, RenderJob, RenderResult};
use crate::port::{Cancel, ProgressSink};
use crate::progress::ProgressParser;

use super::prepare::Prepared;
use super::tail::Tail;

/// Octets lus d'un coup sur stderr : un bloc `-progress` en fait deux
/// cents, une cause d'échec quelques centaines.
const CHUNK: usize = 8 * 1024;

/// Délai au bout duquel la lecture rend la main pour interroger
/// l'annulation, quand ffmpeg n'a rien écrit.
const POLL: Duration = Duration::from_millis(200);

/// Un rendu lancé, et tout ce qu'il faut pour le mener à son terme.
pub(super) struct Render {
    /// Identifiant du rendu, celui que porte chaque ligne du journal.
    pub(super) id: RenderId,
    /// Le processus ffmpeg, et ce qu'il a lancé.
    pub(super) child: Followed,
    /// Ce qui a été posé sur le disque avant le lancement.
    pub(super) prepared: Prepared,
    /// La tâche, pour la sortie à écrire et la durée à atteindre.
    pub(super) job: RenderJob,
    /// Où partent les blocs de progression.
    pub(super) sink: Arc<dyn ProgressSink>,
    /// Ce qu'on interroge entre deux blocs.
    pub(super) cancel: Arc<dyn Cancel>,
}

impl Render {
    /// Suit le rendu jusqu'à son issue et l'envoie dans `done`.
    pub(super) async fn run(mut self, done: oneshot::Sender<Result<RenderResult, Error>>) {
        let outcome = self.follow().await;
        // L'issue ne part qu'une fois le disque dans l'état qu'elle
        // décrit. Celui qui attend cette issue la reçoit pour agir
        // aussitôt — vérifier qu'il ne reste ni sortie partielle ni
        // dossier provisoire, relancer, livrer le fichier — et le dossier
        // provisoire ne s'efface qu'ici, avec `Prepared`. L'envoyer
        // d'abord laisserait l'appelant voir l'état d'avant.
        drop(self);
        // Plus personne n'attend l'issue : rien à rattraper.
        let _ = done.send(outcome);
    }

    async fn follow(&mut self) -> Result<RenderResult, Error> {
        let started = Instant::now();
        let mut stderr = self.child.take_stderr().ok_or(Error::Follow {
            kind: io::ErrorKind::BrokenPipe,
        })?;
        let mut parser = ProgressParser::new(Some(self.expected()));
        let mut tail = Tail::default();
        let mut buffer = vec![0u8; CHUNK];
        loop {
            if self.cancel.is_cancelled() {
                return self.stopped(Error::Cancelled).await;
            }
            let read = match timeout(POLL, stderr.read(&mut buffer)).await {
                Err(_elapsed) => continue,
                Ok(Ok(0)) => break,
                Ok(Ok(read)) => read,
                Ok(Err(error)) => return self.stopped(interrupted(&error)).await,
            };
            tail.push(&buffer[..read]);
            for progress in parser.feed(&buffer[..read]) {
                self.sink.progress(progress);
            }
        }
        self.finish(started, &tail).await
    }

    /// L'issue une fois stderr fermé : ffmpeg n'écrira plus rien.
    async fn finish(&mut self, started: Instant, tail: &Tail) -> Result<RenderResult, Error> {
        let status = match self.child.wait().await {
            Ok(status) => status,
            Err(error) => return self.stopped(interrupted(&error)).await,
        };
        let elapsed = started.elapsed();
        tracing::info!(render = self.id.0, %status, ?elapsed, "ffmpeg terminé");
        // L'arrêt demandé pendant que ffmpeg finissait vaut l'arrêt : ce
        // que l'appelant ne veut plus ne reste pas sur le disque.
        if self.cancel.is_cancelled() {
            return self.discarded(Error::Cancelled).await;
        }
        if !status.success() {
            tracing::warn!(
                render = self.id.0,
                %status,
                stderr = %tail.last_lines(),
                "rendu en échec"
            );
            return self.discarded(Error::Ffmpeg { status }).await;
        }
        Ok(RenderResult {
            path: self.job.output.path.clone(),
            duration: self.expected(),
            elapsed,
        })
    }

    /// Arrête le processus, efface ce que le rendu a écrit, et rend
    /// `error`.
    async fn stopped(&mut self, error: Error) -> Result<RenderResult, Error> {
        // L'objet de tâche terminé sous Windows, `SIGKILL` au groupe
        // ailleurs, et l'attente de tout l'arbre : le `ffmpeg` du `PATH`
        // peut n'être qu'un lanceur (SV-517), et l'effacement qui suit
        // ne tient que si plus rien n'a la sortie ouverte ; il attend le
        // vrai ffmpeg, que cette attente-ci ne couvre pas (SV-524). Pas de
        // `SIGTERM` : ce que ffmpeg aurait clos proprement est effacé
        // juste après.
        if let Err(source) = self.child.kill().await {
            tracing::warn!(render = self.id.0, error = %source, "processus non arrêté");
        }
        self.discarded(error).await
    }

    /// Efface la sortie partielle, le `.srt` livré et les pistes séparées
    /// (SV-484), et rend `error`.
    async fn discarded(&self, error: Error) -> Result<RenderResult, Error> {
        discard(&self.job.output.path).await;
        if let Some(sidecar) = self.prepared.sidecar() {
            discard(sidecar).await;
        }
        for stem in &self.job.mixdown.stems {
            discard(&stem.path).await;
        }
        Err(error)
    }

    /// La durée que le rendu doit atteindre : celle de l'intervalle
    /// demandé, ou de la timeline.
    fn expected(&self) -> Timecode {
        self.job
            .range
            .map_or_else(|| self.job.timeline.duration(), |range| range.duration())
    }
}

/// Efface `path` s'il est là, une fois lâché par le processus arrêté qui
/// l'écrivait (`remove_released`) ; un fichier qui résiste se signale, il
/// ne remplace pas l'échec qui remonte.
async fn discard(path: &Path) {
    match remove_released(path).await {
        Ok(()) => tracing::debug!(path = %path.display(), "fichier du rendu effacé"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "fichier partiel non effacé");
        }
    }
}

/// Le suivi s'est interrompu : le message du système au journal, sa
/// nature dans l'erreur.
fn interrupted(source: &io::Error) -> Error {
    tracing::warn!(error = %source, "suivi du rendu interrompu");
    Error::Follow {
        kind: source.kind(),
    }
}
