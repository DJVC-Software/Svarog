//! Les deux outils par le protocole : une session réelle, un répertoire de
//! travail à soi, et le faux moteur, qui écrit un vrai WAV et compte ses
//! appels (`testing/speech/fake.rs`). Aucune épreuve ne sort sur le réseau.
//!
//! Ce qui importe une voix lance ffprobe, comme `media_import` : sur un
//! poste sans ffmpeg, ces épreuves-là rendent `Ok(())` sans rien affirmer,
//! sauf si `SVAROG_REQUIRE_FFMPEG` est posée, où le saut est une erreur.
//! Ce qui se refuse avant l'import — paramètres, projet, moteur — tourne
//! partout.

use std::error::Error as StdError;
use std::path::Path;
use std::process;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::speech::SpeechEngine;
use crate::testing::{self, FakeSynthesizer, Session, TestResult, Workspace};

mod changed;
mod concurrency;
mod heard;
mod refusals;
mod reusing;
mod swapped;
mod synthesizing;
mod voices;

/// La voix serbe du faux, et sa voix française.
const SERBIAN: &str = "faux-sr";
const FRENCH: &str = "faux-fr";

/// Le faux, qui rend sous le cache du serveur d'épreuve, hors des racines.
fn fake(workspace: &Workspace) -> Result<Arc<FakeSynthesizer>, Box<dyn StdError>> {
    FakeSynthesizer::new(testing::synth_dir(workspace.path()))
}

/// Une session sur un serveur dont le moteur est `engine`.
fn session(workspace: &Workspace, engine: SpeechEngine) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server_speaking(
        workspace.path(),
        engine,
    )?))
}

/// Une session dont le moteur est `fake`, et dont le projet est ouvert.
async fn opened(
    workspace: &Workspace,
    fake: &Arc<FakeSynthesizer>,
) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace, testing::speaking(fake).0)?;
    open(&mut session, workspace).await?;
    Ok(session)
}

/// Ouvre un projet neuf, `projet.svarog` à la racine du test.
async fn open(session: &mut Session, workspace: &Workspace) -> TestResult {
    let params = json!({
        "path": project(workspace).to_string_lossy(),
        "name": "Voix",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    Ok(())
}

/// Le fichier de projet du test.
fn project(workspace: &Workspace) -> std::path::PathBuf {
    workspace.path().join("projet.svarog")
}

/// Ce que `speech_synthesize` répond à `text` dit par `voice`, à `speed`
/// s'il est donné.
async fn synthesize(
    session: &mut Session,
    text: &str,
    voice: &str,
    speed: Option<&str>,
) -> Result<Value, Box<dyn StdError>> {
    let mut params = json!({ "text": text, "voice_id": voice });
    if let Some(speed) = speed {
        params["speed"] = json!(speed);
    }
    session.call("speech_synthesize", params).await
}

/// La réponse d'un outil qui a abouti.
fn success(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus inattendu : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Le refus qu'un résultat porte : `{ code, message, details }`.
fn refusal(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] != json!(true) {
        return Err(format!("résultat sans refus : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Les fichiers d'un dossier, par nom ; vide s'il n'existe pas.
fn files(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut names = std::fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

/// Vrai si ffprobe répond sur ce poste — l'import d'une voix le lance.
///
/// Sans lui, rien n'est affirmé ; avec `SVAROG_REQUIRE_FFMPEG`, son absence
/// est une erreur, comme pour les épreuves du rendu.
///
/// # Errors
///
/// ffprobe absent alors que `SVAROG_REQUIRE_FFMPEG` est posée.
fn ffprobe_present() -> Result<bool, Box<dyn StdError>> {
    // Oracle indépendant des adaptateurs : le système résout `ffprobe` sur
    // le `PATH`, ou ne le trouve pas.
    let found = process::Command::new("ffprobe")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok();
    if !found && std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err("ffprobe absent, et SVAROG_REQUIRE_FFMPEG est posée".into());
    }
    Ok(found)
}
