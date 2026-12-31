//! Un lot, une annulation (SV-403), par le protocole, sur une vraie
//! session : deux coupes d'un seul appel défaites d'un seul retour, et
//! chaque refus d'un lot — d'une opération, de sa forme, de sa taille —
//! qui nomme son rang sans rien écrire.
//!
//! Le projet est la coupe nue de `testing::with_a_bare_cut`, sans média
//! importé : deux clips bout à bout sur « V1 », coupe en 2 s. Chaque
//! attendu est un littéral, ou ce que `timeline_inspect` a lu avant
//! l'écriture.

use std::error::Error as StdError;

use serde_json::{Value, json};

use crate::testing::{self, Session, TestResult, Workspace};

use super::super::EDIT;

/// Une session sur la coupe nue, ouverte.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let path = workspace.path().join("coupe.svarog");
    testing::with_a_bare_cut(&path)?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let open = json!({ "path": path.to_string_lossy() });
    answer(&mut session, "project_open", open, false).await?;
    Ok(session)
}

/// Le contenu structuré d'un appel, s'il aboutit (`refused` faux) ou s'il
/// est refusé (`refused` vrai) ; une erreur sinon.
async fn answer(
    session: &mut Session,
    tool: &str,
    arguments: Value,
    refused: bool,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] != json!(refused) {
        return Err(format!("{tool} : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// La page entière que `session` lit.
async fn inspect(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    answer(session, "timeline_inspect", json!({}), false).await
}

/// Une coupe de « V1 » en `at`.
fn split(track: &Value, at: &str) -> Value {
    json!({ "op": "split", "track_id": track, "at": at })
}

/// L'identifiant de « V1 », lu.
async fn video(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    Ok(inspect(session).await?["tracks"][0]["track_id"].clone())
}

/// Le critère : deux coupes d'un seul lot, le rang avance d'un, les quatre
/// moitiés sont rendues, et un seul `timeline_undo` rend la coupe nue en
/// nommant `batch` ; `timeline_redo` remet les quatre clips.
///
/// Tue : un lot qui pousserait un pas par opération ; un retour qui n'en
/// déferait qu'une ; une étiquette autre que `batch`.
#[tokio::test]
async fn two_splits_in_one_batch_come_back_in_one_undo() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = video(&mut session).await?;
    let before = inspect(&mut session).await?;
    let rank = before["history_position"].as_u64().ok_or("rang absent")?;
    let ops = [split(&track, "1/1"), split(&track, "3/1")];
    let lot = json!({ "op": "batch", "ops": ops });
    let done = answer(&mut session, EDIT, lot, false).await?;
    assert_eq!(done["history_position"], json!(rank + 1), "{done}");
    assert_eq!(done["created_clip_ids"].as_array().map(Vec::len), Some(4));
    let after = inspect(&mut session).await?;
    assert_eq!(after["clips"].as_array().map(Vec::len), Some(4), "{after}");
    let undo = answer(&mut session, "timeline_undo", json!({}), false).await?;
    assert_eq!(undo["undone"], json!(["batch"]), "{undo}");
    let undone = inspect(&mut session).await?;
    assert_eq!(testing::timeline_of(undone)?, testing::timeline_of(before)?);
    answer(&mut session, "timeline_redo", json!({}), false).await?;
    let redone = inspect(&mut session).await?;
    assert_eq!(testing::timeline_of(redone)?, testing::timeline_of(after)?);
    session.end().await
}

/// La troisième coupe tombe sur la borne que la première a posée : refusée
/// après deux coupes écrites. Rien n'est écrit, et le refus nomme le rang
/// 2, son op et le refus du domaine.
///
/// Tue : un lot qui garderait les coupes faites avant le refus ; un refus
/// qui ne dirait pas laquelle.
#[tokio::test]
async fn a_refusal_at_rank_two_writes_nothing_and_names_its_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = video(&mut session).await?;
    let before = inspect(&mut session).await?;
    let ops = [
        split(&track, "1/1"),
        split(&track, "3/1"),
        split(&track, "1/1"),
    ];
    let lot = json!({ "op": "batch", "ops": ops });
    let refused = answer(&mut session, EDIT, lot, true).await?;
    assert_eq!(refused["code"], json!("batch_failed"), "{refused}");
    assert_eq!(refused["details"]["index"], json!(2), "{refused}");
    assert_eq!(refused["details"]["op"], json!("split"), "{refused}");
    let source = &refused["details"]["source"]["code"];
    assert_eq!(source, &json!("at_boundary"), "{refused}");
    assert_eq!(inspect(&mut session).await?, before);
    session.end().await
}

/// Un élément mal écrit au rang 1, un lot au rang 0 : refusés avant toute
/// écriture, l'un en `invalid_params`, l'autre en `nested_batch`, chacun
/// sous `batch_failed` à son rang.
#[tokio::test]
async fn a_malformed_or_nested_element_is_refused_at_its_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = video(&mut session).await?;
    let before = inspect(&mut session).await?;
    let cases = [
        (
            json!([split(&track, "1/1"), { "op": "split" }]),
            1,
            "invalid_params",
        ),
        (json!([{ "op": "batch", "ops": [] }]), 0, "nested_batch"),
    ];
    for (ops, index, code) in cases {
        let lot = json!({ "op": "batch", "ops": ops });
        let refused = answer(&mut session, EDIT, lot, true).await?;
        assert_eq!(refused["code"], json!("batch_failed"), "{refused}");
        assert_eq!(refused["details"]["index"], json!(index), "{refused}");
        assert_eq!(refused["details"]["source"]["code"], json!(code));
    }
    assert_eq!(inspect(&mut session).await?, before);
    session.end().await
}

/// 257 opérations : refusé en `batch_too_large`, le plafond en détails.
#[tokio::test]
async fn a_batch_of_257_operations_is_too_large() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let marker = json!({ "op": "set_marker", "at": "1/1", "label": "m" });
    let lot = json!({ "op": "batch", "ops": vec![marker; 257] });
    let refused = answer(&mut session, EDIT, lot, true).await?;
    assert_eq!(refused["code"], json!("batch_too_large"), "{refused}");
    assert_eq!(refused["details"]["max"], json!(256), "{refused}");
    session.end().await
}

/// Un nom se résout quand son opération se joue (SV-430) : la piste
/// qu'`add_track` vient de poser se nomme dès l'opération suivante du
/// même lot.
///
/// Tue : des noms résolus sur l'état d'avant le lot, qui refuseraient
/// « Voix » en `unknown_track_name`.
#[tokio::test]
async fn a_track_added_in_a_batch_is_named_by_the_next_operation() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let ops = [
        json!({ "op": "add_track", "kind": "audio", "name": "Voix" }),
        json!({ "op": "split", "track": "V1", "at": "1" }),
        json!({ "op": "set_track", "track": "Voix", "muted": true }),
    ];
    let lot = json!({ "op": "batch", "ops": ops });
    let done = answer(&mut session, EDIT, lot, false).await?;
    assert_eq!(done["created_track_ids"].as_array().map(Vec::len), Some(1));
    let page = inspect(&mut session).await?;
    assert_eq!(page["tracks"][1]["name"], json!("Voix"), "{page}");
    assert_eq!(page["tracks"][1]["muted"], json!(true), "{page}");
    session.end().await
}

/// Un clip rendu par une opération et repris en tête de la suivante n'est
/// rendu qu'une fois (SV-474) : deux coupes du même clip font trois
/// morceaux, trois identifiants.
///
/// Tue : les identifiants mis bout à bout sans regarder la jointure, qui
/// rendraient la moitié droite de la première coupe deux fois.
#[tokio::test]
async fn a_clip_carried_from_one_operation_to_the_next_is_named_once() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let track = video(&mut session).await?;
    let ops = [split(&track, "2/5"), split(&track, "1/1")];
    let done = answer(
        &mut session,
        EDIT,
        json!({ "op": "batch", "ops": ops }),
        false,
    )
    .await?;
    session.end().await?;
    let ids = done["created_clip_ids"].as_array().ok_or("ids absents")?;
    let mut unique = ids.clone();
    unique.dedup();
    assert_eq!((ids.len(), &unique), (3, ids), "{done}");
    Ok(())
}
