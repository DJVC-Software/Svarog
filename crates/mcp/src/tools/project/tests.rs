//! Les quatre outils par le protocole : une session réelle, un répertoire
//! de travail à soi, et le fichier écrit sur le disque comme témoin.
//!
//! Rien de ce qu'un test affirme du cycle de vie ne se lit dans la mémoire
//! du service : ce que `new → save → close` a produit est un fichier, et
//! c'est lui que le test relit, comme le ferait un autre logiciel.
//!
//! Aucun média n'est importé, donc aucun processus n'est lancé : ces tests
//! ne demandent ni ffmpeg ni les fixtures de `just fixtures`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::testing::{self, Session, TestResult, Workspace};

mod bounds;
mod lifecycle;
mod refusals;
mod reporting;
mod sessions;
#[cfg(unix)]
mod stuck;

/// Le code d'un refus, sur un appel dont on sait qu'il refuse.
async fn refused_code(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<String, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    let code = refusal(&result)?["code"]
        .as_str()
        .ok_or_else(|| format!("code absent : {result}"))?;
    Ok(code.to_owned())
}

/// Les paramètres d'un projet 1080p à 25 i/s écrit en `path`. Les tests qui
/// mettent la cadence ou la résolution en cause écrivent les leurs.
fn new_params(path: &Path, name: &str) -> Value {
    json!({
        "path": path.to_string_lossy(),
        "name": name,
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    })
}

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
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

/// Le fichier de projet, relu tel qu'il a été écrit.
fn written(path: &Path) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
}
