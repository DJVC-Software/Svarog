//! Une ouverture dont la lecture ne rend pas la main (SV-493).
//!
//! Le fichier de projet est un tube nommé sans écrivain : son ouverture en
//! lecture attend dans le noyau, sans fin, ce que faisait l'ouverture du
//! 25/12. `mkfifo` est lancé par son nom, avec un tableau d'arguments ; un
//! écrivain ouvert puis refermé libère la lecture à la fin de l'épreuve.

use std::fs::OpenOptions;
use std::process::Command;
use std::time::Duration;

use svarog_project::ProjectLock;

use super::*;
use crate::server::{Deadlines, SvarogServer};

/// Ce qu'une réponse qui doit venir attend au plus.
const PATIENCE: Duration = Duration::from_secs(5);

/// Un tube nommé en `path`.
fn fifo(path: &Path) -> TestResult {
    let made = Command::new("mkfifo").arg(path).status()?;
    if !made.success() {
        return Err(format!("mkfifo : {made}").into());
    }
    Ok(())
}

/// Libère le lecteur figé de `path` : un écrivain qui s'ouvre puis se
/// ferme lui rend une fin de fichier.
fn unblock(path: &Path) -> TestResult {
    drop(OpenOptions::new().write(true).open(path)?);
    Ok(())
}

/// L'ouverture de `path` envoyée, puis le refus qu'une autre session reçoit
/// de `timeline_inspect`.
async fn inspected_while_opening(server: SvarogServer, path: &Path) -> Result<String, String> {
    let mut opener = Session::serve(server.session());
    let open = json!({ "name": "project_open", "arguments": { "path": path.to_string_lossy() } });
    opener
        .send("tools/call", open)
        .await
        .map_err(|error| error.to_string())?;
    // Le temps que l'ouverture atteigne sa lecture.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut other = Session::serve(server.session());
    let code = refused_code(&mut other, "timeline_inspect", json!({})).await;
    code.map_err(|error| error.to_string())
}

/// L'épreuve attend depuis un fil hors de l'exécuteur, à deux fils : un
/// exécuteur figé fait échouer l'attente au lieu de la figer avec lui.
#[test]
fn a_stuck_open_leaves_the_project_to_the_other_sessions() -> TestResult {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let workspace = Workspace::new()?;
    let path = workspace.path().join("fige.svarog");
    fifo(&path)?;
    let server = testing::server(workspace.path())?;
    let (answered, answer) = std::sync::mpsc::channel();
    let opened = path.clone();
    runtime.spawn(async move {
        let _ = answered.send(inspected_while_opening(server, &opened).await);
    });
    let code = answer.recv_timeout(PATIENCE);
    unblock(&path)?;
    runtime.shutdown_background();
    assert_eq!(code, Ok(Ok("no_project".to_owned())));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_past_its_deadline_answers_timeout_and_releases_the_lock() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("fige.svarog");
    fifo(&path)?;
    let deadlines = Deadlines {
        open: Duration::from_millis(300),
        ..Deadlines::default()
    };
    let server = testing::server(workspace.path())?.with_deadlines(deadlines);
    let mut session = Session::serve(server.session());
    let arguments = json!({ "path": path.to_string_lossy() });
    let code = tokio::time::timeout(
        PATIENCE,
        refused_code(&mut session, "project_open", arguments),
    )
    .await;
    // Le verrou rendu se reprend, par ce processus même : un `flock` tenu
    // par un autre descripteur le refuserait.
    let retaken = ProjectLock::acquire(&path);
    unblock(&path)?;
    assert_eq!(code??, "timeout");
    assert!(retaken.is_ok(), "verrou encore tenu : {retaken:?}");
    Ok(())
}
