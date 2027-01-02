//! La génération d'un média généré, en arrière-plan (SV-512, ADR 0021,
//! point 3).
//!
//! **Rien ne se génère deux fois.** La clé de la recette dit le fichier :
//! s'il est déjà servi, rien ne part ; s'il est déjà dans le cache du
//! projet — une valeur remise à ce qu'elle était —, il est adopté sans
//! lancer le générateur ; s'il est déjà en génération, on l'attend.
//!
//! **Le clip garde l'ancien fichier jusqu'au nouveau.** Le générateur
//! écrit dans un dossier caché à côté du cache, renommé sous la clé
//! seulement s'il a réussi : un dossier `<clé>/` est toujours un fichier
//! complet, et l'entrée du média ne change qu'à l'adoption.
//!
//! **Une fin réveille toutes les sessions** : l'adoption se fait sous une
//! place neuve du registre (`SvarogServer::session`), si bien que la
//! session qui a posé la recette apprend aussi que le clip a basculé.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rmcp::model::ErrorData;
use svarog_media::Produced;
use svarog_media::generated::Recipe;
use svarog_project::ProjectService;
use svarog_timeline::MediaId;

use crate::error::{ToolError, ToolFailure};
use crate::recipes::{Job, Offer, Status};
use crate::server::SvarogServer;

/// Où en est la génération d'un média, juste après qu'on l'a demandée.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::tools) enum State {
    /// Le fichier de la recette est servi.
    Ready,
    /// Il se génère, à cette fraction.
    Generating(f32),
}

impl SvarogServer {
    /// La part faite de la génération de `key` qui tourne déjà pour `id`.
    fn running(&self, id: MediaId, key: &str) -> Option<f32> {
        match self.recipes().jobs.status(id)? {
            Status::Generating {
                key: running,
                progress,
                ..
            } if running == key => Some(progress),
            _ => None,
        }
    }

    /// Fait servir au média généré `id` le fichier de sa recette : déjà
    /// servi, adopté du cache, ou généré en arrière-plan.
    pub(in crate::tools) fn regenerate(
        &self,
        id: MediaId,
        offer: &Offer,
    ) -> Result<State, ToolFailure> {
        let mut service = self.project()?;
        let generated = service
            .media()
            .index()
            .generated(id)
            .cloned()
            .ok_or_else(|| ToolError::from(svarog_media::Error::UnknownMedia { id }))?;
        let dir = super::folder(&service);
        let key = generated
            .recipe
            .key(&offer.spec, &offer.version, &dir)
            .map_err(ToolError::from)?;
        if generated.served.as_deref() == Some(key.as_str()) {
            self.recipes().jobs.cancel(id);
            return Ok(State::Ready);
        }
        let cache = service.generated_dir().map_err(ToolError::from)?;
        // Une valeur remise à ce qu'elle était : son fichier est déjà là.
        if let Some(path) = produced_in(&cache.join(&key)) {
            self.recipes().jobs.cancel(id);
            adopt(&mut service, id, &path, &key)?;
            return Ok(State::Ready);
        }
        // Un échec retenu ne retient pas : redemander la même recette, c'est
        // réessayer — une dépendance installée depuis, un fichier corrigé.
        if let Some(progress) = self.running(id, &key) {
            return Ok(State::Generating(progress));
        }
        let project = service.path().map_err(ToolError::from)?.to_path_buf();
        drop(service);
        let work = cache.join(format!(".{key}.partial"));
        let launch = Launch {
            key,
            cache,
            project,
            work,
        };
        // Le générateur tourne depuis le dossier de son extension : un
        // fichier d'entrée relatif au projet lui arrive résolu (SV-518).
        let recipe = generated.recipe.resolved(&offer.spec, &dir);
        self.spawn_generation(id, recipe, launch)?;
        Ok(State::Generating(0.0))
    }

    /// Lance la génération de `recipe` pour `id`, sur l'exécuteur.
    fn spawn_generation(
        &self,
        id: MediaId,
        recipe: Recipe,
        launch: Launch,
    ) -> Result<(), ToolFailure> {
        let Some(generators) = self.recipes().generators.clone() else {
            return Ok(());
        };
        let runtime = tokio::runtime::Handle::try_current().map_err(|_| {
            ToolFailure::Broken(ErrorData::internal_error(
                "aucun exécuteur pour générer",
                None,
            ))
        })?;
        let progress = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let seen = Arc::clone(&progress);
        let server = self.session();
        let jobs = Arc::clone(&self.recipes().jobs);
        let key = launch.key.clone();
        jobs.launch(id, key, move || {
            let task = runtime.spawn(async move {
                let permits = server.recipes().jobs.permits();
                // Le sémaphore n'est jamais fermé : un refus n'arrive pas.
                let _turn = permits.acquire_owned().await;
                let outcome = match fresh(&launch.work) {
                    Ok(()) => {
                        let job = Job {
                            recipe,
                            output: launch.work.clone(),
                        };
                        let report = Arc::new(move |fraction: f32| {
                            seen.store(fraction.to_bits(), Ordering::Relaxed);
                        });
                        generators.run(job, report).await
                    }
                    Err(error) => Err(format!("dossier de génération : {error}")),
                };
                let landed =
                    tokio::task::spawn_blocking(move || server.landed(id, &launch, outcome));
                // Un fil de fond qui panique a déjà été journalisé par tokio.
                let _ = landed.await;
            });
            (progress, task.abort_handle())
        });
        Ok(())
    }

    /// Ce qu'une génération finie laisse : son dossier sous sa clé et le
    /// fichier adopté, ou son échec retenu.
    fn landed(&self, id: MediaId, launch: &Launch, outcome: Result<(), String>) {
        let jobs = &self.recipes().jobs;
        if let Err(reason) = outcome {
            // Un dossier partiel n'est jamais servi : l'effacer ne perd rien.
            let _ = fs::remove_dir_all(&launch.work);
            jobs.finish(id, &launch.key, Some(reason));
            return;
        }
        let done = launch.cache.join(&launch.key);
        let adopted = fs::rename(&launch.work, &done)
            .map_err(|error| format!("ranger la génération : {error}"))
            .and_then(|()| self.adopted(id, launch, &done));
        jobs.finish(id, &launch.key, adopted.err());
    }

    /// Le fichier de `done` adopté par le média `id`, si son projet est
    /// encore celui qui est ouvert.
    fn adopted(&self, id: MediaId, launch: &Launch, done: &Path) -> Result<(), String> {
        let path = produced_in(done).ok_or("la génération n'a rien laissé")?;
        let mut service = self
            .project()
            .map_err(|_| "projet indisponible".to_owned())?;
        if service.path().ok() != Some(launch.project.as_path()) {
            // Un autre projet est ouvert : le fichier reste dans le cache
            // du premier, qui l'adoptera à sa prochaine demande.
            return Ok(());
        }
        let produced = Produced {
            path: &path,
            key: &launch.key,
        };
        service
            .adopt_generated(id, produced)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// Le fichier `path`, rangé sous `key`, servi désormais par `id`.
fn adopt(
    service: &mut ProjectService,
    id: MediaId,
    path: &Path,
    key: &str,
) -> Result<(), ToolFailure> {
    let produced = Produced { path, key };
    service
        .adopt_generated(id, produced)
        .map_err(ToolError::from)?;
    Ok(())
}

/// Ce qu'une génération lancée doit savoir en finissant.
struct Launch {
    key: String,
    cache: PathBuf,
    project: PathBuf,
    /// Le dossier caché où le générateur écrit, renommé sous `key`
    /// seulement s'il a réussi.
    work: PathBuf,
}

/// Le dossier `work`, vide.
fn fresh(work: &Path) -> std::io::Result<()> {
    if work.exists() {
        fs::remove_dir_all(work)?;
    }
    fs::create_dir_all(work)
}

/// Ce que le dossier `done` sert : son seul fichier, ou le dossier même
/// pour des images numérotées ; `None` s'il n'existe pas ou est vide.
pub(in crate::tools) fn produced_in(done: &Path) -> Option<PathBuf> {
    let files: Vec<PathBuf> = fs::read_dir(done)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        })
        .collect();
    match files.as_slice() {
        [] => None,
        [only] => Some(only.clone()),
        _ => Some(done.to_path_buf()),
    }
}
