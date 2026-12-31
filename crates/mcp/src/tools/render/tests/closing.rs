//! `render_start` pendant qu'une autre session ferme le projet (SV-275).
//!
//! L'outil prend l'instantané de la timeline sous le verrou du projet,
//! puis attend la file — au premier rendu, la sonde du poste, plusieurs
//! secondes. Sur le serveur partagé, une autre session peut fermer le
//! projet et en ouvrir un autre dans cette attente. Le moteur d'ici la
//! tient ouverte à la demande du test : la fenêtre se joue à coup sûr, et
//! non au hasard d'un ordonnancement.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{Value, json};
use svarog_render::RenderQueue;
use tokio::sync::Notify;

use crate::render::{EngineError, Preview, RenderEngine, Unavailable};
use crate::testing::{self, Session, TestResult, Workspace};

use super::{ONE, Outcome, START, Script, finished, launched, scripted, success};

/// Un moteur dont la file attend le signal du test avant de se rendre,
/// comme celle du binaire attend la sonde du poste.
struct Gated {
    queue: Arc<RenderQueue>,
    /// Sonné quand `render_start` attend la file.
    waiting: Notify,
    /// Le test l'ouvre quand l'autre session a fini.
    open: Notify,
}

impl RenderEngine for Gated {
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>> {
        Box::pin(async move {
            self.waiting.notify_one();
            self.open.notified().await;
            Ok(Arc::clone(&self.queue))
        })
    }

    fn built(&self) -> Option<Arc<RenderQueue>> {
        None
    }

    // Aucune épreuve d'ici ne regarde : le refus d'un poste sans ffmpeg.
    fn preview(&self) -> Pin<Box<dyn Future<Output = Result<Preview, EngineError>> + Send + '_>> {
        Box::pin(std::future::ready(Err(EngineError::NoFfmpeg(
            Unavailable::NotFound,
        ))))
    }
}

/// Un projet neuf en `name` sous `workspace`, une piste vidéo nommée
/// `track` dedans.
async fn project_with_track(
    session: &mut Session,
    workspace: &Workspace,
    name: &str,
    track: &str,
) -> TestResult {
    let params = json!({
        "path": workspace.path().join(name).to_string_lossy(),
        "name": name,
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    let added = json!({ "op": "add_track", "kind": "video", "name": track });
    success(&session.call("timeline_edit", added).await?)?;
    Ok(())
}

/// Pendant que `render_start` attend la file, l'autre session ferme le
/// projet et en ouvre un second : le rendu soumis est celui du premier,
/// pris avant l'attente, et non celui que la fermeture a mis à sa place.
///
/// Tombe si l'instantané se prenait après l'attente de la file : le
/// moteur recevrait la piste du second projet.
#[tokio::test]
async fn a_render_started_before_another_session_closes_renders_the_first_project() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let renderer = scripted(&script, Vec::new(), Outcome::Done(finished()?));
    let engine = Arc::new(Gated {
        queue: Arc::new(RenderQueue::new(Arc::new(renderer), ONE)?),
        waiting: Notify::new(),
        open: Notify::new(),
    });
    let server = testing::server_with(workspace.path(), Arc::clone(&engine) as _)?;
    let mut starter = Session::serve(server.clone());
    let mut closer = Session::serve(server);
    project_with_track(&mut starter, &workspace, "premier.svarog", "du-premier").await?;

    let output = workspace.path().join("rendu.mp4");
    let params = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let meanwhile = async {
        engine.waiting.notified().await;
        success(&closer.call("project_close", json!({})).await?)?;
        project_with_track(&mut closer, &workspace, "second.svarog", "du-second").await?;
        engine.open.notify_one();
        Ok::<(), Box<dyn std::error::Error>>(())
    };
    let (answer, interleaved) = tokio::join!(starter.call(START, params), meanwhile);
    interleaved?;
    let answer: Value = answer?;
    assert!(success(&answer)?["render_id"].is_string(), "{answer}");
    assert_eq!(launched(&script, 0).await?.tracks, ["du-premier"]);
    starter.end().await?;
    closer.end().await?;
    Ok(())
}
