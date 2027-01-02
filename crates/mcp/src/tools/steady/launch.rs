//! L'analyse d'un média à stabiliser, en arrière-plan (SV-522), au régime
//! des générations (`tools/media/recipe/launch.rs`).
//!
//! **Rien ne s'analyse deux fois.** Une clé dont le fichier est dans le
//! cache est servie ; une clé en cours d'analyse s'attend. Un échec ou
//! une annulation retenus ne se relancent pas d'eux-mêmes — la lecture,
//! l'aperçu et l'export redemandent l'index à chaque fois, et une
//! analyse annulée repartirait aussitôt — : seul un réglage de la
//! stabilisation par `set_clip` la reprend.
//!
//! **Le fichier n'est nommé par sa clé qu'une fois complet** : ffmpeg
//! écrit sous `.<clé>.partial.trf`, renommé après un succès.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use svarog_media::MediaIndex;
use svarog_project::ProjectService;
use svarog_render::Detect;

use super::Wanted;
use crate::recipes::{Progress, Status};
use crate::server::SvarogServer;

/// Ce que retient une analyse qu'aucune construction de ffmpeg du poste
/// ne peut mener.
pub(super) const UNAVAILABLE: &str =
    "ce ffmpeg n'a pas libvidstab (vidstabdetect, vidstabtransform) : installer un ffmpeg qui l'a";

/// Ce que retient une analyse annulée.
pub(super) const CANCELLED: &str = "analyse annulée";

impl SvarogServer {
    /// L'index des médias du projet de `service`, qui nomme chaque
    /// analyse finie des clips stabilisés ; celles qui manquent sont
    /// lancées, et relancées après un échec si `retry`.
    pub(in crate::tools) fn steadied(&self, service: &ProjectService, retry: bool) -> MediaIndex {
        let index = service.media().index().clone();
        let (Ok(editor), Ok(dir)) = (service.editor(), service.stabilize_dir()) else {
            return index;
        };
        let wanted = super::wanted(editor.timeline(), &index);
        for one in wanted.values() {
            if !one.file(&dir).is_file() {
                self.analyze(one, &dir, retry);
            }
        }
        super::named(index, wanted.values(), &dir)
    }

    /// Lance les analyses qui manquent aux clips stabilisés du projet de
    /// `service`, et relance celles qui ont échoué ou ont été annulées :
    /// ce que fait un réglage de la stabilisation.
    pub(in crate::tools) fn steady_again(&self, service: &ProjectService) {
        drop(self.steadied(service, true));
    }

    /// Arrête l'analyse de `media`, s'il y en a une, et la retient
    /// annulée ; vrai si elle tournait.
    pub(in crate::tools) fn steady_cancel(&self, media: svarog_timeline::MediaId) -> bool {
        self.steady().jobs.halt(media, CANCELLED).is_some()
    }

    /// Lance l'analyse `wanted` dans `dir`, si rien ne la retient.
    fn analyze(&self, wanted: &Wanted, dir: &Path, retry: bool) {
        let jobs = &self.steady().jobs;
        match jobs.status(wanted.media) {
            Some(Status::Generating { key, .. }) if key == wanted.key => return,
            Some(Status::Failed { key, .. }) if key == wanted.key && !retry => return,
            _ => {}
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!(key = %wanted.key, "aucun exécuteur pour analyser");
            return;
        };
        let progress = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let seen = Arc::clone(&progress);
        let server = self.session();
        let (task_wanted, dir) = (wanted.clone(), dir.to_path_buf());
        jobs.launch(wanted.media, wanted.key.clone(), move || {
            let task = runtime.spawn(async move {
                let permits = server.steady().jobs.permits();
                // Le sémaphore n'est jamais fermé : un refus n'arrive pas.
                let _turn = permits.acquire_owned().await;
                let report: Progress = Arc::new(move |fraction: f32| {
                    seen.store(fraction.to_bits(), Ordering::Relaxed);
                });
                let outcome = run(&server, &task_wanted, &dir, report).await;
                let jobs = &server.steady().jobs;
                jobs.finish(task_wanted.media, &task_wanted.key, outcome.err());
            });
            (progress, task.abort_handle())
        });
    }
}

/// L'analyse `wanted` menée par l'analyse du moteur, son fichier rangé
/// sous sa clé dans `dir`.
async fn run(
    server: &SvarogServer,
    wanted: &Wanted,
    dir: &Path,
    report: Progress,
) -> Result<(), String> {
    // Sans ffmpeg, aucune analyse non plus : le refus est le même.
    let preview = server
        .renders()
        .preview()
        .await
        .map_err(|_| UNAVAILABLE.to_owned())?;
    if !preview.steady.detects() {
        return Err(UNAVAILABLE.to_owned());
    }
    fs::create_dir_all(dir).map_err(|error| format!("cache de stabilisation : {error}"))?;
    let partial: PathBuf = wanted.partial(dir);
    let detect = Detect {
        source: wanted.source.clone(),
        duration: wanted.duration,
        shakiness: wanted.shakiness,
        output: partial.clone(),
    };
    let done = preview.steady.analyze(detect, report).await.and_then(|()| {
        fs::rename(&partial, wanted.file(dir))
            .map_err(|error| format!("ranger l'analyse : {error}"))
    });
    if done.is_err() {
        // Un fichier partiel n'est jamais lu : l'effacer ne perd rien.
        let _ = fs::remove_file(&partial);
    }
    done
}
