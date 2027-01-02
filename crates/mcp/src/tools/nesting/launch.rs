//! Le pré-rendu d'un bloc imbriqué, en arrière-plan (SV-525), au régime
//! des analyses de stabilisation (`tools/steady/launch.rs`).
//!
//! **Rien ne se rend deux fois.** Une clé dont le fichier est dans le
//! cache est adoptée sans rendre ; une clé en cours de rendu s'attend. Un
//! échec retenu ne se relance pas de lui-même : l'export, qui redemande
//! les pré-rendus, le relancerait à chaque appel ; seule une nouvelle
//! imbrication, ou la réouverture du projet, le reprend.
//!
//! **Le rendu passe par la file des exports** : il y prend son tour, et
//! `render_list` le montre. Une fin adopte le fichier sous une place neuve
//! du registre (`SvarogServer::session`), si bien que chaque session
//! apprend que le bloc a basculé, puis relance les blocs qui citaient
//! celui-là.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use svarog_media::{MediaIndex, Produced};
use svarog_project::ProjectService;
use svarog_render::{
    AudioCodec, Container, Encoding, Fit, OutputPreset, RenderJob, RenderOutput, RenderStatus,
    VideoCodec,
};
use svarog_timeline::{Timeline, TimelineSettings};

use super::Wanted;
use crate::recipes::Status;
use crate::server::SvarogServer;

/// Combien attendre entre deux lectures de l'état du rendu.
const POLL: Duration = Duration::from_millis(200);

/// Ce qu'un pré-rendu lancé emporte : sa tâche, et où il se range.
struct Launch {
    wanted: Wanted,
    job: RenderJob,
    dir: PathBuf,
    project: PathBuf,
}

impl SvarogServer {
    /// Lance les pré-rendus qui manquent aux blocs du projet de
    /// `service` ; ceux dont le fichier est déjà dans le cache sont
    /// adoptés sur place.
    pub(in crate::tools) fn nest_again(&self, service: &mut ProjectService) {
        let (Ok(dir), Ok(project)) = (service.nested_dir(), service.path().map(Path::to_path_buf))
        else {
            return;
        };
        let Ok(settings) = service.editor().map(|editor| editor.timeline().settings()) else {
            return;
        };
        for wanted in super::wanted(service.media().index(), settings) {
            let file = wanted.file(&dir);
            if file.is_file() {
                adopt(service, &wanted, &file);
                continue;
            }
            if self.rendering(&wanted) {
                continue;
            }
            let Some(job) = job(service.media().index(), &wanted, settings, &dir) else {
                tracing::warn!(key = %wanted.key, "bloc sans rendu possible");
                continue;
            };
            let (dir, project) = (dir.clone(), project.clone());
            self.spawn_nest(Launch {
                wanted,
                job,
                dir,
                project,
            });
        }
    }

    /// Vrai si `wanted` se rend déjà, ou a échoué sous la même clé.
    fn rendering(&self, wanted: &Wanted) -> bool {
        matches!(
            self.nests().status(wanted.media),
            Some(Status::Generating { key, .. } | Status::Failed { key, .. }) if key == wanted.key
        )
    }

    /// Lance `launch` sur l'exécuteur, s'il y en a un.
    fn spawn_nest(&self, launch: Launch) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!(key = %launch.wanted.key, "aucun exécuteur pour pré-rendre");
            return;
        };
        let progress = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let seen = Arc::clone(&progress);
        let server = self.session();
        let (media, key) = (launch.wanted.media, launch.wanted.key.clone());
        self.nests().launch(media, key, move || {
            let task = runtime.spawn(async move {
                let outcome = render(&server, &launch, &seen).await;
                let landed =
                    tokio::task::spawn_blocking(move || server.nest_landed(&launch, outcome));
                // Un fil de fond qui panique a déjà été journalisé par tokio.
                let _ = landed.await;
            });
            (progress, task.abort_handle())
        });
    }

    /// Ce qu'un pré-rendu fini laisse : son fichier adopté, puis les blocs
    /// qui l'attendaient lancés ; ou son échec retenu.
    fn nest_landed(&self, launch: &Launch, outcome: Result<(), String>) {
        let Launch { wanted, dir, .. } = launch;
        let adopted = outcome.and_then(|()| {
            let mut service = self
                .project()
                .map_err(|_| "projet indisponible".to_owned())?;
            if service.path().ok() != Some(launch.project.as_path()) {
                // Un autre projet est ouvert : le fichier reste dans le
                // cache du premier, qui l'adoptera à sa prochaine demande.
                return Ok(());
            }
            adopt(&mut service, wanted, &wanted.file(dir));
            self.nest_again(&mut service);
            Ok(())
        });
        self.nests()
            .finish(wanted.media, &wanted.key, adopted.err());
    }
}

/// La tâche qui rend le contenu de `wanted` vers son fichier partiel.
fn job(
    index: &MediaIndex,
    wanted: &Wanted,
    settings: TimelineSettings,
    dir: &Path,
) -> Option<RenderJob> {
    let nested = index.nested(wanted.media)?;
    let timeline: Timeline = nested.nest.timeline(settings).ok()?;
    let encoding = Encoding::new(VideoCodec::Ffv1, AudioCodec::Pcm16, Container::Mkv).ok()?;
    let output = RenderOutput {
        path: wanted.partial(dir),
        preset: OutputPreset::Custom(encoding),
        prefer_hardware: false,
        subtitles: None,
        fit: Fit::Exact,
    };
    RenderJob::new(Arc::new(timeline), Arc::new(index.clone()), output, None).ok()
}

/// Le rendu de `launch` par la file, suivi jusqu'à sa fin, son fichier
/// rangé sous sa clé.
async fn render(server: &SvarogServer, launch: &Launch, seen: &AtomicU32) -> Result<(), String> {
    fs::create_dir_all(&launch.dir).map_err(|error| format!("cache des blocs : {error}"))?;
    let queue = server
        .renders()
        .queue()
        .await
        .map_err(|error| error.to_string())?;
    let id = queue.submit(launch.job.clone());
    let partial = launch.wanted.partial(&launch.dir);
    let done = loop {
        match queue.status(id) {
            Some(RenderStatus::Done(_)) => break Ok(()),
            Some(RenderStatus::Failed(error)) => break Err(error.to_string()),
            Some(RenderStatus::Cancelled) => break Err("pré-rendu annulé".to_owned()),
            None => break Err("pré-rendu oublié par la file".to_owned()),
            Some(RenderStatus::Running(Some(progress))) => {
                if let Some(percent) = progress.percent {
                    let fraction = f32::from(percent.value()) / 100.0;
                    seen.store(fraction.to_bits(), Ordering::Relaxed);
                }
            }
            Some(RenderStatus::Queued | RenderStatus::Running(None)) => {}
        }
        tokio::time::sleep(POLL).await;
    };
    let done = done.and_then(|()| {
        fs::rename(&partial, launch.wanted.file(&launch.dir))
            .map_err(|error| format!("ranger le pré-rendu : {error}"))
    });
    if done.is_err() {
        // Un fichier partiel n'est jamais lu : l'effacer ne perd rien.
        let _ = fs::remove_file(&partial);
    }
    done
}

/// Le fichier `file` adopté par le bloc de `wanted` ; un échec est
/// journalisé, et le bloc reste sans fichier.
fn adopt(service: &mut ProjectService, wanted: &Wanted, file: &Path) {
    let rendered = Produced {
        path: file,
        key: &wanted.key,
    };
    if let Err(error) = service.adopt_nest(wanted.media, rendered) {
        tracing::warn!(key = %wanted.key, %error, "pré-rendu non adopté");
    }
}
