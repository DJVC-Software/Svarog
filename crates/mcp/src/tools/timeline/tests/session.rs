//! L'outil par le protocole : publié, câblé au projet ouvert, et refusant
//! sans lui.
//!
//! Ce que les autres tests mesurent est la réponse ; ce que ceux-ci
//! mesurent est le chemin qui l'y mène — le routeur, le service, le verrou.

use crate::testing::{self, Session, Workspace};

use super::*;

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Un projet 1080p à 25 i/s, écrit dans `workspace`.
fn new_project(workspace: &Workspace) -> Value {
    json!({
        "path": workspace.path().join("un.svarog").to_string_lossy(),
        "name": "Un",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    })
}

#[tokio::test]
async fn the_tool_reads_the_timeline_of_the_open_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    session.call("project_new", new_project(&workspace)).await?;
    let result = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    let response = &result["structuredContent"];
    assert_eq!(response["duration"], json!("0/1"), "{result}");
    assert_eq!(response["duration_display"], json!("00:00:00.000"));
    assert_eq!(
        response["tracks"],
        json!([]),
        "un projet neuf n'a pas de piste"
    );
    assert_eq!(response["clips"], json!([]));
    assert_eq!(response["next_cursor"], Value::Null);
    Ok(())
}

/// Sans projet ouvert, il n'y a pas de timeline à lire : c'est le service
/// qui le dit, sous le code que les outils du cycle de vie rendent déjà.
#[tokio::test]
async fn inspecting_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let result = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(result["isError"], json!(true), "{result}");
    assert_eq!(result["structuredContent"]["code"], json!("no_project"));
    Ok(())
}
