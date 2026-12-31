//! Une sortie sous le dossier provisoire (SV-491), de bout en bout : la
//! garde de `render_start` est bien celle des sorties.

use serde_json::{Value, json};

use crate::SvarogServer;
use crate::testing::{self, Session, TestResult, Workspace};

use super::{START, refusal, success};

/// Le code que `render_start` vers `output` reçoit de `server`, sur un
/// projet neuf nommé `name`.
async fn start_refused(
    server: SvarogServer,
    workspace: &Workspace,
    name: &str,
    output: &str,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut session = Session::serve(server);
    let params = json!({
        "path": workspace.path().join(name).to_string_lossy(),
        "name": "Rendu",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    let start = json!({ "output": output, "preset": "youtube_1080p" });
    let code = refusal(&session.call(START, start).await?)?["code"].clone();
    session.end().await?;
    Ok(code)
}

/// Le poste d'épreuve n'a pas ffmpeg : le refus qui suit la garde est
/// celui-là. Sous le dossier provisoire, la sortie passe la garde ; sans
/// lui, la même sortie reste `path_outside_roots`.
#[tokio::test]
async fn render_start_into_the_scratch_dir_passes_the_path_guard() -> TestResult {
    let workspace = Workspace::new()?;
    let scratch = workspace.outside("provisoire");
    std::fs::create_dir_all(&scratch)?;
    let output = scratch.join("essai.mp4").to_string_lossy().into_owned();
    let scratched = testing::server_scratched(workspace.path(), &scratch)?;
    let admitted = start_refused(scratched, &workspace, "a.svarog", &output).await;
    let plain = testing::server(workspace.path())?;
    let refused = start_refused(plain, &workspace, "b.svarog", &output).await;
    let _ = std::fs::remove_dir_all(&scratch);
    assert_ne!(admitted?, json!("path_outside_roots"));
    assert_eq!(refused?, json!("path_outside_roots"));
    Ok(())
}
