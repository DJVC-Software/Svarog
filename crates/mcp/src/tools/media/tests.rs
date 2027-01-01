//! Les trois outils par le protocole : une session réelle, un répertoire
//! de travail à soi, et les médias de `just fixtures` comme sources.
//!
//! Ce qui touche un média touche ffmpeg : `media_import` sonde et encode,
//! `media_info` peut refaire une vignette. Ces tests-là lancent donc de
//! vrais processus, et rendent `Ok(())` sans rien affirmer sur un poste
//! sans ffmpeg — avec ffmpeg mais sans fixtures, ils échouent en disant
//! quoi lancer, comme ceux de `media` (SV-050). La CI génère toujours les
//! fixtures avant de tester.
//!
//! Ce qui se joue à la frontière — une limite hors bornes, un curseur
//! forgé, un identifiant qui n'en est pas, aucun projet ouvert — ne touche
//! aucun média et tourne partout.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process;

use serde_json::{Value, json};
use svarog_timeline::MediaId;

use crate::testing::{self, Session, TestResult, Workspace};

mod analyzing;
mod beating;
mod blocks;
mod catalog;
mod cutting;
mod describing;
mod effects;
mod generating;
mod hushing;
mod importing;
mod listing;
mod nesting;
mod placing;
mod recipes;
mod sequencing;
mod shelving;
mod snapping;
mod steadying;
mod thumbnails;
mod transitioning;

/// L'identifiant du domaine sur cet entier, par la forme qu'il sérialise :
/// l'entier nu (ADR 0005).
fn id(raw: u64) -> Result<MediaId, Box<dyn StdError>> {
    Ok(serde_json::from_value(json!(raw))?)
}

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Une session sur un projet neuf, ouvert : l'état que les trois outils
/// exigent.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Médias",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    Ok(session)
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

// Oracle indépendant des adaptateurs : le système résout `ffprobe` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffprobe")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

/// Le média de test `name`, ou `None` sur un poste sans ffmpeg — il n'y
/// aurait rien à importer.
///
/// Le répertoire est celui que le harnais déclare en racine
/// (`testing::fixtures_dir`) : les deux doivent nommer le même, sans quoi
/// l'import serait refusé par `path_outside_roots`.
fn fixture(name: &str) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let media = testing::fixtures_dir().join(name);
    if !media.is_file() {
        return Err(format!(
            "fixture {} absente : lancer `just fixtures`",
            media.display()
        )
        .into());
    }
    Ok(Some(media))
}

/// Importe `media` dans le projet ouvert de `session` et rend ce que
/// l'outil a répondu.
async fn import(session: &mut Session, media: &Path) -> Result<Value, Box<dyn StdError>> {
    let params = json!({ "path": media.to_string_lossy() });
    session.call("media_import", params).await
}

/// L'identifiant qu'un import a rendu.
fn imported_id(result: &Value) -> Result<String, Box<dyn StdError>> {
    success(result)?["media_id"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("media_id absent : {result}").into())
}
