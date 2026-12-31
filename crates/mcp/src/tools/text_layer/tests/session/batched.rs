//! Le lot de `text_layer_edit` (SV-441) : plusieurs calques en un appel,
//! un pas d'historique, tout ou rien.

use serde_json::{Value, json};

use crate::testing::timeline_of;

use super::{EDIT, TestResult, Workspace, add_track, inspect, opened, succeeded, title_on};

/// Un titre de `start` à `start + 1` s, sur la piste nommée `Titres`.
fn titled(start: &str) -> Value {
    let mut title = title_on("");
    let fields = title
        .as_object_mut()
        .map(|fields| fields.remove("track_id"));
    assert!(fields.is_some(), "{title}");
    title["track"] = json!("Titres");
    title["range"] = json!({ "start": start, "duration": "1" });
    title
}

#[tokio::test]
async fn a_batch_creates_every_layer_in_one_step_and_returns_their_ids_in_order() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "text", "Titres").await?;
    let ops = json!([titled("0"), titled("2"), titled("4.52")]);
    let done = succeeded(&mut session, EDIT, json!({ "op": "batch", "ops": ops })).await?;
    let created = done["created_layer_ids"]
        .as_array()
        .ok_or("identifiants absents")?;
    assert_eq!(created.len(), 3, "{done}");
    assert_eq!(done["history_position"], json!(2), "{done}");

    let page = inspect(&mut session).await?;
    let layers = page["layers"].as_array().ok_or("calques absents")?;
    let ids: Vec<&Value> = layers.iter().map(|layer| &layer["id"]).collect();
    assert_eq!(ids, created.iter().collect::<Vec<_>>(), "{page}");
    assert_eq!(layers[2]["range"]["start"], json!("113/25"), "{page}");
    let undone = succeeded(&mut session, "timeline_undo", json!({ "steps": 1 })).await?;
    assert_eq!(undone["undone"], json!(["batch"]), "{undone}");
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn a_refused_layer_in_a_batch_writes_nothing_and_names_its_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "text", "Titres").await?;
    let before = timeline_of(inspect(&mut session).await?)?;
    // Le troisième chevauche le premier : le domaine le refuse au jeu.
    let ops = json!([titled("0"), titled("2"), titled("0.5")]);
    let refused = session
        .call(EDIT, json!({ "op": "batch", "ops": ops }))
        .await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let error = &refused["structuredContent"];
    assert_eq!(error["code"], json!("batch_failed"), "{refused}");
    assert_eq!(error["details"]["index"], json!(2), "{refused}");
    assert_eq!(timeline_of(inspect(&mut session).await?)?, before);
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn a_batch_inside_a_batch_is_refused_at_its_rank_as_nested() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "text", "Titres").await?;
    let ops = json!([titled("0"), { "op": "batch", "ops": [] }]);
    let refused = session
        .call(EDIT, json!({ "op": "batch", "ops": ops }))
        .await?;
    let error = &refused["structuredContent"];
    assert_eq!(error["code"], json!("batch_failed"), "{refused}");
    assert_eq!(error["details"]["index"], json!(1), "{refused}");
    assert_eq!(
        error["details"]["source"]["code"],
        json!("nested_batch"),
        "{refused}"
    );
    session.end().await?;
    Ok(())
}
