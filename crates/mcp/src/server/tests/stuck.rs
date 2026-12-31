//! Un appel figé ne fige que lui (SV-493).
//!
//! Le 25/12, un appel resté sans fin tenait le `Mutex` du projet, et chaque
//! appel suivant l'attendait sur un fil de l'exécuteur : passé autant
//! d'appels que de fils, plus rien ne répondait. L'épreuve tient le projet
//! sur un fil à elle, comme l'appel figé le tenait, envoie plus d'appels
//! qui le demandent que l'exécuteur n'a de fils, puis mesure qu'une autre
//! session est encore servie.

use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use super::*;
use crate::server::Deadlines;
use crate::testing::Journal;

/// Ce qu'une réponse qui doit venir attend au plus.
const PATIENCE: Duration = Duration::from_secs(5);

/// Les appels qui attendent le projet : plus que les deux fils de
/// l'exécuteur de l'épreuve.
const WAITING: usize = 4;

/// Le projet de `server`, tenu sur un fil à lui jusqu'à la chute de ce qui
/// est rendu.
fn hold_project(server: &SvarogServer) -> Result<Sender<()>, Box<dyn StdError>> {
    let (taken, held) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let holder = server.clone();
    thread::spawn(move || {
        let _project = holder.project();
        let _ = taken.send(());
        let _ = released.recv();
    });
    held.recv_timeout(PATIENCE)?;
    Ok(release)
}

/// `WAITING` sessions, chacune avec un appel envoyé qui demande le projet.
async fn waiting_on_the_project(server: &SvarogServer) -> Result<Vec<Session>, String> {
    let mut sessions = Vec::with_capacity(WAITING);
    for _ in 0..WAITING {
        let mut session = Session::serve(server.session());
        let call = json!({ "name": "timeline_inspect", "arguments": {} });
        session
            .send("tools/call", call)
            .await
            .map_err(|error| error.to_string())?;
        sessions.push(session);
    }
    Ok(sessions)
}

/// Un exécuteur à deux fils, à lui : l'épreuve attend sa réponse depuis
/// un fil qui n'en est pas, si bien qu'un exécuteur figé fait échouer
/// l'attente au lieu de la figer avec lui.
fn two_threads() -> Result<tokio::runtime::Runtime, std::io::Error> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
}

#[test]
fn a_call_stuck_on_the_project_leaves_another_session_answering() -> TestResult {
    let runtime = two_threads()?;
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let release = hold_project(&server)?;
    let (answered, answer) = mpsc::channel();
    runtime.spawn(async move {
        let waiting = waiting_on_the_project(&server).await;
        let mut light = Session::serve(server.session());
        let call = light.call("speech_voices", json!({})).await;
        let _ = answered.send(waiting.map(|_| call.is_ok()));
    });
    let reply = answer.recv_timeout(PATIENCE);
    drop(release);
    runtime.shutdown_background();
    assert_eq!(
        reply,
        Ok(Ok(true)),
        "speech_voices sans réponse pendant que le projet est tenu"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_past_its_deadline_answers_timeout() -> TestResult {
    let workspace = Workspace::new()?;
    let deadlines = Deadlines {
        call: Duration::from_millis(200),
        ..Deadlines::default()
    };
    let server = testing::server(workspace.path())?.with_deadlines(deadlines);
    let release = hold_project(&server)?;
    let mut session = Session::serve(server.session());
    let call = session.call("timeline_inspect", json!({}));
    let result = tokio::time::timeout(PATIENCE, call).await;
    drop(release);
    let result = result??;
    assert_eq!(result["isError"], json!(true));
    assert_eq!(result["structuredContent"]["code"], "timeout");
    assert_eq!(
        result["structuredContent"]["details"],
        json!({ "tool": "timeline_inspect", "limit_ms": 200 })
    );
    Ok(())
}

#[tokio::test]
async fn every_call_leaves_a_line_on_arrival_and_one_with_its_outcome() -> TestResult {
    let (journal, _guard) = Journal::on_this_thread("svarog_mcp=info");
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let mut session = Session::serve(server.session());
    session.call("project_save", json!({})).await?;
    let lines = journal.lines();
    let arrived = lines
        .iter()
        .find(|line| line.contains("appel d'outil reçu"))
        .ok_or("aucune ligne d'arrivée")?;
    assert!(arrived.contains("tool=\"project_save\""), "{arrived}");
    assert!(arrived.contains("session="), "{arrived}");
    let answered = lines
        .iter()
        .find(|line| line.contains("appel d'outil rendu"))
        .ok_or("aucune ligne de réponse")?;
    assert!(answered.contains("outcome=\"no_project\""), "{answered}");
    assert!(answered.contains("elapsed_ms="), "{answered}");
    Ok(())
}
