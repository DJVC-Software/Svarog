//! La pagination de `render_status` : l'ordre, le curseur, et ce que la
//! rétention de la file lui fait.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::testing::{Session, TestResult, Workspace};

use super::{Outcome, STATUS, Script, bench, finished, refusal, scripted, start, success, until};

/// Les identifiants d'une page, dans l'ordre où elle les rend.
async fn ids(
    session: &mut Session,
    params: Value,
) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let listed = session.call(STATUS, params).await?;
    let page = success(&listed)?;
    let renders = page["renders"]
        .as_array()
        .ok_or_else(|| format!("page sans rendus : {page}"))?;
    Ok(renders.iter().map(|render| render["id"].clone()).collect())
}

/// Le curseur d'une page, ou `null` sur la dernière.
async fn next(session: &mut Session, params: Value) -> Result<Value, Box<dyn std::error::Error>> {
    let listed = session.call(STATUS, params).await?;
    Ok(success(&listed)?["next_cursor"].clone())
}

/// La file promet un ordre total par identifiant croissant, et un
/// identifiant ne ressert jamais : un rendu soumis entre deux pages porte
/// un identifiant supérieur et atterrit derrière, sans faire sauter ni
/// répéter une ligne. Reprendre l'empreinte de `timeline/cursor.rs`, qui
/// compte les éléments, périmerait la page à chaque soumission — le cas
/// nominal d'une file.
#[tokio::test]
async fn a_render_submitted_between_two_pages_lands_behind_without_skipping_a_line() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let mut submitted = Vec::new();
    for rank in 0..3 {
        submitted.push(start(&mut session, &workspace, &format!("sortie-{rank}.mp4")).await?);
    }
    let first = ids(&mut session, json!({ "limit": 2 })).await?;
    let cursor = next(&mut session, json!({ "limit": 2 })).await?;
    assert_eq!(first.len(), 2, "{first:?}");
    assert_ne!(cursor, json!(null), "un troisième rendu attend derrière");
    // Une page pleine qui épuise la file n'a pas de suivante : rendre un
    // curseur ici ferait boucler indéfiniment l'agent qui le recopie, sur
    // une dernière page qui se répète.
    let whole = next(&mut session, json!({ "limit": 50 })).await?;
    assert_eq!(whole, json!(null), "trois rendus tiennent dans cinquante");

    // Soumis après la première page : il ne peut pas s'y glisser.
    submitted.push(start(&mut session, &workspace, "tardif.mp4").await?);
    let second = ids(
        &mut session,
        json!({ "limit": 2, "cursor": cursor.clone() }),
    )
    .await?;
    // La seconde page de deux lignes en porte deux et clôt la liste.
    let last = next(&mut session, json!({ "limit": 2, "cursor": cursor })).await?;
    assert_eq!(last, json!(null), "{second:?}");
    session.end().await?;

    let read: Vec<Value> = first.into_iter().chain(second).collect();
    let expected: Vec<Value> = submitted.into_iter().map(Value::String).collect();
    assert_eq!(read, expected);
    Ok(())
}

/// Combien de rendus terminés la file garde ; au-delà, elle oublie les
/// plus anciens. Écrit ici et non importé : ce test doit voir la rétention
/// telle qu'elle est, pas telle que la file la nomme.
const KEPT: usize = 50;

/// Un curseur dont le rendu a été oublié n'est pas périmé : on reprend
/// après une *valeur*, qu'elle désigne encore quelque chose ou non, et la
/// suite est exactement celle des identifiants supérieurs. Recopier la
/// règle de péremption de `media_list` ferait refuser ce curseur, alors
/// que l'oubli est le cas nominal d'une file.
#[tokio::test]
async fn a_cursor_resumes_after_a_render_that_retention_forgot() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    // Tous ont le droit de finir : ce sont les issues qui entrent dans la
    // rétention, et il en faut plus qu'elle n'en garde.
    let submitted = KEPT + 5;
    script.release(submitted);
    let mut names = Vec::new();
    for rank in 0..submitted {
        names.push(start(&mut session, &workspace, &format!("sortie-{rank}.mp4")).await?);
    }
    let last = names.last().ok_or("aucun rendu soumis")?.clone();
    // Un seul fil, pris dans l'ordre : le dernier fini, tous le sont.
    until(&mut session, &last, "done").await?;

    let kept = ids(&mut session, json!({ "limit": 50 })).await?;
    assert_eq!(kept.len(), KEPT, "la file en garde cinquante");
    let forgotten = names.first().ok_or("aucun rendu soumis")?;
    assert!(
        !kept.contains(&json!(forgotten)),
        "le plus ancien n'a pas été oublié : {kept:?}"
    );

    // Le curseur nomme un rendu que la file ne connaît plus.
    let resumed = ids(
        &mut session,
        json!({ "limit": 50, "cursor": format!("r:{forgotten}") }),
    )
    .await?;
    session.end().await?;
    assert_eq!(resumed, kept, "la suite n'est pas celle des identifiants");
    Ok(())
}

/// Un `render_id` à `null` n'est pas un `render_id` absent (SV-493) : le
/// 25/12, un client a recopié l'identifiant d'un `render_start` refusé —
/// `null` — dans `render_status`, qui a rendu la liste entière, vide, à
/// chaque interrogation. Rien n'y valait « fini », et le client a
/// interrogé quinze minutes, jusqu'à ce qu'on le tue. Une liste vide est
/// une réponse juste à « quels rendus ? », pas à « où en est ce rendu ? ».
#[tokio::test]
async fn a_null_render_id_is_refused_rather_than_read_as_every_render() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let asked = session.call(STATUS, json!({ "render_id": null })).await?;
    let refused = refusal(&asked)?;
    assert_eq!(refused["code"], json!("invalid_id"), "{refused}");
    assert_eq!(
        refused["details"]["parameter"],
        json!("render_id"),
        "{refused}"
    );
    // Absent, il garde son sens : tous les rendus, ici aucun.
    let listed = ids(&mut session, json!({})).await?;
    assert!(listed.is_empty(), "{listed:?}");
    session.end().await?;
    Ok(())
}
