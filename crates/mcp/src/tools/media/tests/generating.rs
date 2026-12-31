//! `media_import {generate}` par le protocole (SV-472) : un son demandé à
//! un fournisseur simulé, rendu par ffmpeg depuis `lavfi`, rangé dans
//! `generer/` à côté du projet, importé et posé ; et les refus d'un
//! fournisseur que la fenêtre n'a pas branché ou pas confirmé.

use std::sync::{Arc, Mutex, PoisonError};

use super::*;
use crate::generate::{GenerateError, Generated, Generating, Generator, SoundKind, SoundRequest};

/// Un fournisseur simulé : il note chaque demande et rend `answer`.
struct Fake {
    answer: Result<Vec<u8>, GenerateError>,
    asked: Mutex<Vec<SoundRequest>>,
}

impl Generator for Fake {
    fn generate(&self, request: SoundRequest) -> Generating<'_> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        let answer = self.answer.clone().map(|bytes| Generated {
            bytes,
            mime: "audio/wav".into(),
            cost: None,
        });
        Box::pin(async move { answer })
    }
}

/// Un son d'une seconde et demie tiré de `sine` ; `None` sans ffmpeg.
fn rendered(dir: &Path) -> Result<Option<Vec<u8>>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let output = dir.join("rendu.wav");
    let status = process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:duration=1.5",
        ])
        .arg(&output)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    Ok(Some(std::fs::read(output)?))
}

/// Une session sur un projet neuf à une piste « Bruitages », son serveur
/// génère par `fake`.
async fn generating(workspace: &Workspace, fake: &Arc<Fake>) -> Result<Session, Box<dyn StdError>> {
    let generator = Arc::clone(fake) as Arc<dyn Generator>;
    let mut session = Session::serve(testing::server(workspace.path())?.with_generator(generator));
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Générer",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
        "tracks": [{ "kind": "audio", "name": "Bruitages" }],
    });
    success(&session.call("project_new", params).await?)?;
    Ok(session)
}

fn fake(answer: Result<Vec<u8>, GenerateError>) -> Arc<Fake> {
    Arc::new(Fake {
        answer,
        asked: Mutex::default(),
    })
}

fn whoosh() -> Value {
    json!({ "generate": {
        "kind": "effect", "prompt": "Un whoosh court", "provider": "elevenlabs", "duration": "1.5",
    } })
}

/// LE CRITÈRE : un bruitage généré est rangé à côté du projet, importé et
/// posé sur sa piste ; la réponse nomme le fichier, jamais son chemin.
#[tokio::test]
async fn a_generated_effect_is_shelved_beside_the_project_imported_and_laid() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(bytes) = rendered(workspace.path())? else {
        return Ok(());
    };
    let fake = fake(Ok(bytes));
    let mut session = generating(&workspace, &fake).await?;
    let mut params = whoosh();
    params["track"] = json!("Bruitages");
    let answer = session.call("media_import", params).await?;
    session.end().await?;
    let answer = success(&answer)?;
    assert_eq!(
        answer["generated"]["file_name"],
        json!("un-whoosh-court.wav"),
        "{answer}"
    );
    assert_eq!(answer["generated"]["provider"], json!("elevenlabs"));
    assert!(
        answer["media_id"].is_string() && answer["created_clip_ids"].is_array(),
        "{answer}"
    );
    let leaked = answer
        .to_string()
        .contains(&*workspace.path().to_string_lossy());
    let kept = workspace.path().join("generer/un-whoosh-court.wav");
    assert!(!leaked && kept.is_file(), "{answer}");
    let asked = fake
        .asked
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(
        (asked[0].kind, asked[0].millis),
        (SoundKind::Effect, Some(1_500))
    );
    Ok(())
}

/// LE CRITÈRE : un fournisseur que la fenêtre n'a pas confirmé est refusé
/// par son nom, et rien n'est rangé.
#[tokio::test]
async fn a_provider_never_confirmed_in_the_window_is_refused_by_name() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Err(GenerateError::Unconfirmed("elevenlabs".into())));
    let mut session = generating(&workspace, &fake).await?;
    let answer = session.call("media_import", whoosh()).await?;
    session.end().await?;
    let refused = refusal(&answer)?;
    assert_eq!(refused["code"], json!("provider_unconfirmed"), "{refused}");
    assert_eq!(refused["details"]["provider"], json!("elevenlabs"));
    assert!(!workspace.path().join("generer").exists());
    Ok(())
}

#[tokio::test]
async fn without_a_generator_a_generation_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let answer = session.call("media_import", whoosh()).await?;
    session.end().await?;
    assert_eq!(refusal(&answer)?["code"], json!("no_generator"));
    Ok(())
}

#[tokio::test]
async fn path_and_generate_together_are_refused_before_any_request() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Err(GenerateError::Failed("jamais".into())));
    let mut session = generating(&workspace, &fake).await?;
    let mut params = whoosh();
    params["path"] = json!(workspace.path().join("x.wav").to_string_lossy());
    let answer = session.call("media_import", params).await?;
    session.end().await?;
    assert_eq!(refusal(&answer)?["code"], json!("invalid_params"));
    assert!(
        fake.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    );
    Ok(())
}
