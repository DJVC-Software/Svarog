//! `media_import {recipe}` par le protocole (SV-512) : une recette posée,
//! posée sur sa piste, générée en arrière-plan par un générateur simulé,
//! puis servie ; une recette inchangée qui ne régénère rien ; une valeur
//! hors bornes refusée par son nom ; une nouvelle valeur qui arrête la
//! génération en cours ; un rendu refusé tant qu'une recette n'a jamais
//! été générée.
//!
//! Le générateur simulé écrit ses images par ffmpeg depuis `lavfi` : les
//! épreuves qui en attendent un fichier rendent `Ok(())` sans ffmpeg.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use svarog_media::generated::{GeneratorSpec, WrittenGenerator};

use super::*;
use crate::recipes::{Generators, Job, Offer, Progress, Running};

mod posing;
mod refusing;
mod tuning;

/// Ce que le générateur simulé fait d'une demande.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Behaviour {
    /// Écrit cinquante images numérotées.
    Frames,
    /// N'en finit jamais.
    Hang,
}

/// Un générateur simulé : il compte ses lancements, retient s'il a été
/// arrêté, et fait ce que `behaviour` dit.
struct Fake {
    behaviour: Behaviour,
    runs: AtomicUsize,
    dropped: Arc<AtomicBool>,
    offered: Mutex<Result<(), String>>,
    /// La valeur `data` de chaque génération lancée, telle qu'il l'a reçue.
    data: Mutex<Vec<Value>>,
}

/// Lâché, il dit que la génération a été arrêtée.
struct Tripwire(Arc<AtomicBool>);

impl Drop for Tripwire {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn spec() -> Result<GeneratorSpec, Box<dyn StdError>> {
    let written: WrittenGenerator = serde_json::from_value(json!({
        "id": "courbe", "title": "Courbe", "output": "video_alpha",
        "duration": "2", "frame_rate": "25", "width": 64, "height": 36,
        "param": [
            {"name": "title", "kind": "text", "default": "Prix", "max_length": 20},
            {"name": "points", "kind": "number", "min": 2, "max": 50, "default": 12},
            {"name": "data", "kind": "file", "extensions": ["csv"]}
        ]
    }))?;
    Ok(written.judged()?)
}

impl Generators for Fake {
    fn offer(&self, _: &str, _: &str) -> Result<Offer, String> {
        self.offered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        Ok(Offer {
            spec: spec().map_err(|error| error.to_string())?,
            version: "0.1.0".into(),
        })
    }

    fn run(&self, job: Job, progress: Progress) -> Running {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let data = job.recipe.values.get("data").cloned().unwrap_or_default();
        self.data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(data);
        let behaviour = self.behaviour;
        let tripwire = Tripwire(Arc::clone(&self.dropped));
        Box::pin(async move {
            progress(0.5);
            if behaviour == Behaviour::Hang {
                tokio::time::sleep(Duration::from_secs(600)).await;
            }
            let written = tokio::task::spawn_blocking(move || frames(&job.output)).await;
            // Arrivée au bout : la génération n'a pas été arrêtée.
            std::mem::forget(tripwire);
            written.map_err(|error| error.to_string())?
        })
    }
}

/// Cinquante images de 64 × 36 dans `dir`.
fn frames(dir: &Path) -> Result<(), String> {
    let status = process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x36:r=25",
        ])
        .args(["-frames:v", "50"])
        .arg(dir.join("%05d.png"))
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("ffmpeg : {status}"))
    }
}

fn fake(behaviour: Behaviour) -> Arc<Fake> {
    Arc::new(Fake {
        behaviour,
        runs: AtomicUsize::new(0),
        dropped: Arc::default(),
        offered: Mutex::new(Ok(())),
        data: Mutex::default(),
    })
}

/// Une session sur un projet neuf à une piste vidéo « Graphes », son
/// serveur génère par `fake`.
async fn served(workspace: &Workspace, fake: &Arc<Fake>) -> Result<Session, Box<dyn StdError>> {
    let generators = Arc::clone(fake) as Arc<dyn Generators>;
    let mut session =
        Session::serve(testing::server(workspace.path())?.with_generators(generators));
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Recettes",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
        "tracks": [{ "kind": "video", "name": "Graphes" }],
    });
    success(&session.call("project_new", params).await?)?;
    Ok(session)
}

fn curve(values: &Value) -> Value {
    json!({ "recipe": { "extension": "graphes", "generator": "courbe", "values": values } })
}

fn tuned(id: &str, values: &Value) -> Value {
    json!({ "recipe": { "media_id": id, "values": values } })
}

/// L'état de génération que `media_info` dit de `id`, une fois sorti de
/// `generating`, dans les vingt secondes.
async fn settled(session: &mut Session, id: &str) -> Result<Value, Box<dyn StdError>> {
    for _ in 0..200 {
        let info = session
            .call("media_info", json!({ "media_id": id }))
            .await?;
        let info = success(&info)?.clone();
        if info["generated"]["state"] != json!("generating") {
            return Ok(info);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err("la génération ne finit pas".into())
}

/// LE CRITÈRE : une recette posée a aussitôt son identifiant et son clip,
/// se génère en arrière-plan, puis sert son fichier du cache du projet.
#[tokio::test]
async fn a_recipe_is_posed_laid_generated_then_served() -> TestResult {
    let workspace = Workspace::new()?;
    if !ffmpeg_installed() {
        return Ok(());
    }
    let fake = fake(Behaviour::Frames);
    let mut session = served(&workspace, &fake).await?;
    let mut params = curve(&json!({ "title": "Loyers" }));
    params["track"] = json!("Graphes");
    let answer = session.call("media_import", params).await?;
    let answer = success(&answer)?.clone();
    assert_eq!(
        answer["generated"]["state"],
        json!("generating"),
        "{answer}"
    );
    assert!(answer["created_clip_ids"].is_array(), "{answer}");
    let id = answer["media_id"].as_str().ok_or("media_id")?.to_owned();
    let info = settled(&mut session, &id).await?;
    session.end().await?;
    assert_eq!(info["generated"]["state"], json!("ready"), "{info}");
    assert_eq!(info["info"]["duration"], json!("2/1"), "{info}");
    assert_eq!(info["generated"]["values"]["title"], json!("Loyers"));
    let cache = workspace.path().join("projet.svarog.d/generated");
    assert_eq!(
        std::fs::read_dir(cache)?.count(),
        1,
        "un dossier sous sa clé"
    );
    Ok(())
}

/// LE CRITÈRE : une recette inchangée ne régénère rien, et une valeur
/// remise à ce qu'elle était reprend son fichier du cache sans relancer.
#[tokio::test]
async fn an_unchanged_recipe_generates_nothing_twice() -> TestResult {
    let workspace = Workspace::new()?;
    if !ffmpeg_installed() {
        return Ok(());
    }
    let fake = fake(Behaviour::Frames);
    let mut session = served(&workspace, &fake).await?;
    let answer = session.call("media_import", curve(&json!({}))).await?;
    let id = imported_id(&answer)?;
    settled(&mut session, &id).await?;
    let same = session
        .call("media_import", tuned(&id, &json!({ "points": 12 })))
        .await?;
    assert_eq!(
        success(&same)?["generated"]["state"],
        json!("ready"),
        "{same}"
    );
    session
        .call("media_import", tuned(&id, &json!({ "points": 20 })))
        .await?;
    settled(&mut session, &id).await?;
    let back = session
        .call("media_import", tuned(&id, &json!({ "points": 12 })))
        .await?;
    session.end().await?;
    assert_eq!(
        success(&back)?["generated"]["state"],
        json!("ready"),
        "{back}"
    );
    assert_eq!(
        fake.runs.load(Ordering::SeqCst),
        2,
        "12 puis 20, jamais 12 deux fois"
    );
    Ok(())
}
