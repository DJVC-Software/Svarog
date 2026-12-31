//! Ce que `timeline_undo` rend des trois opérations : leur nom, et l'état
//! d'avant chacune.

use serde_json::json;

use crate::testing::timeline_of;

use super::{EDIT, TestResult, Workspace, add_track, create_title, inspect, opened, succeeded};

/// Chaque opération se défait sous son nom, et l'état d'avant revient :
/// la référence est la page lue avant elle, jamais un littéral, sans le
/// rang d'historique que le retour a fait bouger (SV-269).
#[tokio::test]
async fn undo_names_each_operation_and_brings_back_the_state_before_it() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = add_track(&mut session, "text", "Titres").await?;
    let empty = timeline_of(inspect(&mut session).await?)?;
    let layer = create_title(&mut session, &track).await?;
    let created = timeline_of(inspect(&mut session).await?)?;
    let update = json!({ "op": "update", "layer_id": layer, "content": "Autre" });
    succeeded(&mut session, EDIT, update).await?;
    let updated = timeline_of(inspect(&mut session).await?)?;
    let delete = json!({ "op": "delete", "layer_id": layer });
    succeeded(&mut session, EDIT, delete).await?;

    for (name, before) in [
        ("text_layer_delete", &updated),
        ("text_layer_update", &created),
        ("text_layer_create", &empty),
    ] {
        let undone = succeeded(&mut session, "timeline_undo", json!({ "steps": 1 })).await?;
        assert_eq!(undone["undone"], json!([name]), "{undone}");
        let after = timeline_of(inspect(&mut session).await?)?;
        assert_eq!(&after, before, "après {name}");
    }
    session.end().await?;
    Ok(())
}
