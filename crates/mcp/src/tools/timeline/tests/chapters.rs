//! `chapters` par le protocole (SV-448) : la liste à coller, ses
//! avertissements, et son refus en compagnie d'un paramètre de page.

use crate::testing::{self, Session, Workspace};

use super::*;

/// Un projet ouvert dont la timeline porte deux marqueurs nommés et un
/// sans titre.
async fn marked(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = Session::serve(testing::server(workspace.path())?);
    let project = json!({
        "path": workspace.path().join("chapitres.svarog").to_string_lossy(),
        "name": "Chapitres",
        "frame_rate": "24/1",
        "resolution": { "width": 1080, "height": 1920 },
    });
    session.call("project_new", project).await?;
    for (at, label) in [("75.5", "Le duel"), ("12", "Le marché"), ("40", "")] {
        let marker = json!({ "op": "set_marker", "at": at, "label": label, "color": "red" });
        let set = session.call("timeline_edit", marker).await?;
        assert_ne!(set["isError"], json!(true), "{set}");
    }
    Ok(session)
}

#[tokio::test]
async fn chapters_list_the_named_markers_from_zero_and_warn_without_refusing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = marked(&workspace).await?;
    let result = session
        .call("timeline_inspect", json!({ "chapters": true }))
        .await?;
    session.end().await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    let response = &result["structuredContent"];
    assert_eq!(
        response["text"],
        json!("00:00 Introduction\n00:12 Le marché\n01:15 Le duel")
    );
    assert_eq!(response["chapters"][2]["at"], json!("75/1"), "{response}");
    assert_eq!(response["chapters"][2]["title"], json!("Le duel"));
    // La timeline vide dure zéro : le dernier chapitre n'y a aucune durée.
    let codes: Vec<&Value> = response["warnings"]
        .as_array()
        .ok_or("warnings absent")?
        .iter()
        .map(|warning| &warning["code"])
        .collect();
    assert_eq!(codes, [&json!("short_chapter")], "{response}");
    Ok(())
}

#[tokio::test]
async fn chapters_with_a_page_parameter_are_refused_by_exclusive_params() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = marked(&workspace).await?;
    let result = session
        .call("timeline_inspect", json!({ "chapters": true, "limit": 10 }))
        .await?;
    session.end().await?;
    assert_eq!(result["isError"], json!(true), "{result}");
    assert_eq!(
        result["structuredContent"]["code"],
        json!("exclusive_params")
    );
    assert_eq!(
        result["structuredContent"]["details"]["parameter"],
        json!("limit")
    );
    Ok(())
}
