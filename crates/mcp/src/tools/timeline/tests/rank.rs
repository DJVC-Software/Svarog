//! Le rang d'historique au résumé (SV-269) : lu du domaine, sur chaque
//! page, et nommé du mot que `timeline_undo` rendrait.
//!
//! Les critères du ticket se jouent sur une vraie session : le rang n'a de
//! sens que lu sur l'éditeur du projet ouvert, après les écritures d'un
//! autre outil. Chaque attendu est un littéral, ou ce qu'un autre outil a
//! rendu ; jamais ce que `timeline_inspect` lit. Le trim, qui demande un
//! média importé, est à part (`trimmed`) ; ce qui ne tient qu'à la page —
//! un historique vidé par sa profondeur, le curseur — se joue sur
//! [`inspect`] sans session (`paged`).

use crate::testing::{self, Session, Workspace};

use super::*;

mod paged;
mod trimmed;

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Une session sur un projet neuf, créé par `project_new`.
async fn created(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace)?;
    let params = json!({
        "path": workspace.path().join("rang.svarog").to_string_lossy(),
        "name": "Rang",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    done(&mut session, "project_new", params).await?;
    Ok(session)
}

/// La réponse de `tool`, refusée ou non rendue étant une erreur.
async fn done(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] == json!(true) {
        return Err(format!("{tool} refusé : {result}").into());
    }
    result
        .get("structuredContent")
        .cloned()
        .ok_or_else(|| format!("{tool} sans contenu structuré : {result}").into())
}

/// Ajoute une piste vidéo nommée `name` et rend la réponse de l'écriture.
async fn add_track(session: &mut Session, name: &str) -> Result<Value, Box<dyn StdError>> {
    let added = json!({ "op": "add_track", "kind": "video", "name": name });
    done(session, "timeline_edit", added).await
}

/// Les quatre champs du rang d'une page, chacun exigé.
///
/// Un champ absent est une erreur et non un `null` : `page["next_undo"]`
/// lirait `null` d'un champ oublié comme d'un côté vide, et les deux cas se
/// liraient pareil.
fn rank(page: &Value) -> Result<Value, Box<dyn StdError>> {
    let mut rank = serde_json::Map::new();
    for field in [
        "history_position",
        "redo_position",
        "next_undo",
        "next_redo",
    ] {
        let value = page
            .get(field)
            .ok_or_else(|| format!("{field} absent du résumé : {page}"))?;
        rank.insert(field.to_owned(), value.clone());
    }
    Ok(Value::Object(rank))
}

/// Tue : un rang recalculé sur la timeline — trois écritures n'y laissent
/// qu'une piste —, figé, ou pris de l'autre côté.
#[tokio::test]
async fn an_edit_and_the_inspect_after_it_read_the_same_history_position() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = created(&workspace).await?;
    add_track(&mut session, "V1").await?;
    let spare = add_track(&mut session, "V2").await?;
    let spare = spare["created_track_ids"][0].clone();
    let removed = json!({ "op": "remove_track", "track_id": spare });
    let written = done(&mut session, "timeline_edit", removed).await?;
    let read = done(&mut session, "timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(read["history_position"], written["history_position"]);
    assert_eq!(read["history_position"], json!(3), "{read}");
    assert_eq!(read["tracks"].as_array().map(Vec::len), Some(1), "{read}");
    Ok(())
}

/// Tue : un retour qui ne bougerait que l'un des deux rangs, ou les deux
/// rangs échangés.
#[tokio::test]
async fn an_undo_lowers_the_position_by_one_and_raises_the_redo_position_by_one() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = created(&workspace).await?;
    add_track(&mut session, "V1").await?;
    add_track(&mut session, "V2").await?;
    let before = done(&mut session, "timeline_inspect", json!({})).await?;
    done(&mut session, "timeline_undo", json!({})).await?;
    let after = done(&mut session, "timeline_inspect", json!({})).await?;
    session.end().await?;
    let read = |page: &Value, field: &str| {
        page[field]
            .as_u64()
            .ok_or_else(|| format!("{field} : {page}"))
    };
    let position = (
        read(&before, "history_position")?,
        read(&after, "history_position")?,
    );
    let redo = (
        read(&before, "redo_position")?,
        read(&after, "redo_position")?,
    );
    assert_eq!(position.1 + 1, position.0, "{before} puis {after}");
    assert_eq!(redo.1, redo.0 + 1, "{before} puis {after}");
    assert_eq!((position, redo), ((2, 1), (0, 1)));
    Ok(())
}

/// Le rang est au résumé, non à la page : une page d'un seul clip sur
/// deux, qui n'est pas la dernière, le porte.
///
/// Tue : le rang omis quand `limit` vaut un, ou écrit sur la seule
/// dernière page ; la prochaine annulation nommée de l'inverse que le
/// retour jouerait (`remove_track` pour l'ajout).
#[tokio::test]
async fn a_page_of_one_carries_the_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("coupe.svarog");
    testing::with_a_bare_cut(&path)?;
    let mut session = session(&workspace)?;
    done(
        &mut session,
        "project_open",
        json!({ "path": path.to_string_lossy() }),
    )
    .await?;
    add_track(&mut session, "V2").await?;
    let page = done(&mut session, "timeline_inspect", json!({ "limit": 1 })).await?;
    session.end().await?;
    assert!(page["next_cursor"].is_string(), "une page pleine : {page}");
    assert_eq!(page["clips"].as_array().map(Vec::len), Some(1), "{page}");
    let expected = json!({
        "history_position": 1, "redo_position": 0,
        "next_undo": "add_track", "next_redo": null,
    });
    assert_eq!(rank(&page)?, expected);
    Ok(())
}

/// Sur un projet neuf, les deux rangs à zéro et les deux noms écrits
/// `null` : présents, et non omis comme un champ oublié.
///
/// Tue : un côté vide écrit `""` au lieu de `null`, un rang compté à
/// partir de un.
#[tokio::test]
async fn a_new_project_reads_both_ranks_at_zero_and_both_names_written_null() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = created(&workspace).await?;
    let page = done(&mut session, "timeline_inspect", json!({})).await?;
    session.end().await?;
    let expected = json!({
        "history_position": 0, "redo_position": 0,
        "next_undo": null, "next_redo": null,
    });
    assert_eq!(rank(&page)?, expected);
    Ok(())
}
