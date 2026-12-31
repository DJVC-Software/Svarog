//! L'outil par le protocole : ce que l'agent écrit, relit par
//! `timeline_inspect`, défait par `timeline_undo` — et ce qu'il lit quand
//! l'outil refuse.
//!
//! Aucun média n'est importé : aucun processus n'est lancé, et ces tests
//! tournent sur un poste sans ffmpeg. Les pistes viennent de
//! `timeline_edit { op: "add_track" }`, comme l'agent les crée.

use std::error::Error as StdError;

use serde_json::{Value, json};

use crate::testing::{self, Session, TestResult, Workspace};

use super::super::EDIT;

mod batched;
mod refusals;
mod undoing;

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Une session dont le projet est ouvert, sur une timeline sans piste.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Montage",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = session.call("project_new", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// Le contenu structuré d'un résultat, refus ou succès.
fn structured(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Le contenu structuré d'un appel qui doit aboutir.
async fn succeeded(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] == json!(true) {
        return Err(format!("{tool} refusé : {result}").into());
    }
    Ok(structured(&result)?.clone())
}

/// Ajoute une piste `kind` et rend son identifiant.
async fn add_track(
    session: &mut Session,
    kind: &str,
    name: &str,
) -> Result<String, Box<dyn StdError>> {
    let arguments = json!({ "op": "add_track", "kind": kind, "name": name });
    let added = succeeded(session, "timeline_edit", arguments).await?;
    Ok(added["created_track_ids"][0]
        .as_str()
        .ok_or_else(|| format!("aucune piste créée : {added}"))?
        .to_owned())
}

/// Pose « Titre » sur `track` en `[0, 2)` et rend son identifiant.
async fn create_title(session: &mut Session, track: &str) -> Result<String, Box<dyn StdError>> {
    let created = succeeded(session, EDIT, title_on(track)).await?;
    Ok(created["created_layer_ids"][0]
        .as_str()
        .ok_or_else(|| format!("aucun calque créé : {created}"))?
        .to_owned())
}

/// Un `create` de « Titre » sur `track` en `[0, 2)`, blanc à 48 px.
fn title_on(track: &str) -> Value {
    json!({
        "op": "create",
        "track_id": track,
        "range": { "start": "0/1", "duration": "2/1" },
        "content": "Titre",
        "style": {
            "font_family": "DejaVu Sans",
            "size_px": 48,
            "color": "#ffffffff",
            "align": "center",
        },
    })
}

/// La page entière de `timeline_inspect` : la référence d'un état se relit
/// par l'outil de lecture, jamais par un littéral.
async fn inspect(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    succeeded(session, "timeline_inspect", json!({})).await
}

/// Le critère de SV-145 que ce dépôt peut éprouver sans `preview_frame`,
/// qui n'existe pas encore (SV-149) : le calque créé se relit, avec son
/// texte, par l'outil de lecture.
#[tokio::test]
async fn a_layer_created_on_a_text_track_is_read_back_by_inspect_with_its_text() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = add_track(&mut session, "text", "Titres").await?;
    let mut arguments = title_on(&track);
    arguments["range"] = json!({ "start": "00:00:01.000", "duration": "2/1" });
    arguments["content"] = json!("Bonjour");
    let created = succeeded(&mut session, EDIT, arguments).await?;
    assert_eq!(created["history_position"], json!(2), "{created}");
    let id = created["created_layer_ids"][0].clone();
    assert!(id.is_string(), "{created}");

    let page = inspect(&mut session).await?;
    let layers = page["layers"].as_array().ok_or("calques absents")?;
    assert_eq!(layers.len(), 1, "{page}");
    assert_eq!(layers[0]["id"], id, "{page}");
    assert_eq!(layers[0]["track_id"], json!(track), "{page}");
    assert_eq!(layers[0]["content"], json!("Bonjour"), "{page}");
    assert_eq!(layers[0]["range"]["start"], json!("1/1"), "{page}");
    assert_eq!(layers[0]["range"]["end"], json!("3/1"), "{page}");
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn without_an_open_project_the_tool_is_refused_by_no_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let refused = session.call(EDIT, title_on("0")).await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(structured(&refused)?["code"], json!("no_project"));
    session.end().await?;
    Ok(())
}
