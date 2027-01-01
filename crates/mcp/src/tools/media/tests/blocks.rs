//! Éditer le contenu d'un bloc par le protocole (SV-526) : `timeline_inspect
//! {block}` le lit, `timeline_edit batch {block}` l'écrit en un pas de
//! l'historique du projet, le bloc se pré-rend de nouveau, et
//! `timeline_undo` remet son contenu d'avant ; la réouverture efface le
//! pré-rendu qu'aucun bloc ne sert plus.

use super::nesting::{nested, stacked};
use super::*;
use crate::testing::Machine;

/// Le nombre de clips que `page`, une page de `timeline_inspect`, montre.
fn clips(page: &Value) -> Option<usize> {
    page["clips"].as_array().map(Vec::len)
}

/// Le projet de `workspace` enregistré, fermé et rouvert par `session` ;
/// combien son cache des blocs compte de fichiers avant, puis après.
async fn reopened(
    session: &mut Session,
    workspace: &Workspace,
) -> Result<(usize, usize), Box<dyn StdError>> {
    let cache = workspace.path().join("projet.svarog.d").join("nested");
    let before = std::fs::read_dir(&cache)?.count();
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;
    let path = workspace.path().join("projet.svarog");
    let open = json!({ "path": path.to_string_lossy() });
    success(&session.call("project_open", open).await?)?;
    Ok((before, std::fs::read_dir(&cache)?.count()))
}

/// LE CRITÈRE : un lot écrit dans un bloc coupe son contenu, pas la
/// timeline du projet, en un pas ; le bloc se pré-rend de nouveau ; le
/// retour remet le contenu d'avant sous le nom du lot ; la réouverture
/// efface le pré-rendu qu'aucun bloc ne sert plus.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_in_a_block_writes_its_content_in_one_step_and_renders_it_again() -> TestResult {
    let (Some(media), Some(machine)) = (
        fixture("testsrc-720p-noaudio-5s.mp4")?,
        Machine::detect().await?,
    ) else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let (mut session, pair) = stacked(&workspace, server, &media).await?;
    let nest = json!({ "op": "nest", "clip_ids": pair });
    let done = success(&session.call("timeline_edit", nest).await?)?.clone();
    let block = nested(&mut session, "ready").await?["id"].clone();
    let split = json!({ "op": "split", "track": "V1", "at": "2/5" });
    let batch = json!({ "op": "batch", "block": block, "ops": [split] });
    let cut = success(&session.call("timeline_edit", batch).await?)?.clone();
    let inside = session
        .call("timeline_inspect", json!({ "block": block }))
        .await?;
    let outside = session.call("timeline_inspect", json!({})).await?;
    nested(&mut session, "ready").await?;
    let undone = session.call("timeline_undo", json!({})).await?;
    let back = session
        .call("timeline_inspect", json!({ "block": block }))
        .await?;
    let (before, after) = reopened(&mut session, &workspace).await?;
    session.end().await?;
    let rank = done["history_position"].as_u64().map(|rank| rank + 1);
    assert_eq!(cut["history_position"], json!(rank), "{cut}");
    assert_eq!(clips(success(&inside)?), Some(3), "{inside}");
    assert_eq!(clips(success(&outside)?), Some(1), "{outside}");
    assert_eq!(success(&undone)?["undone"], json!(["batch"]), "{undone}");
    assert_eq!(clips(success(&back)?), Some(2), "{back}");
    assert_eq!(before, 2, "un pré-rendu par contenu");
    assert_eq!(
        after, 1,
        "la réouverture efface celui qu'aucun bloc ne sert"
    );
    Ok(())
}

/// LE CRITÈRE : un média qui n'est pas un bloc est refusé à la lecture
/// comme à l'écriture, sans rien écrire.
#[tokio::test]
async fn a_media_that_is_no_block_is_refused_by_not_a_block() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let (mut session, _) = stacked(&workspace, server, &media).await?;
    let split = json!({ "op": "split", "track": "V1", "at": "2/5" });
    let batch = json!({ "op": "batch", "block": "0", "ops": [split] });
    let written = session.call("timeline_edit", batch).await?;
    let read = session
        .call("timeline_inspect", json!({ "block": "0" }))
        .await?;
    let page = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let source = |refused: &Value| refused["details"]["source"]["code"].clone();
    assert_eq!(
        source(refusal(&written)?),
        json!("not_a_block"),
        "{written}"
    );
    assert_eq!(source(refusal(&read)?), json!("not_a_block"), "{read}");
    assert_eq!(clips(success(&page)?), Some(2), "{page}");
    Ok(())
}

/// LE CRITÈRE : `media_list` ne porte le contenu d'un bloc que sous
/// `nested_content`, et la ressource du projet toujours : la fenêtre
/// ouvre le bloc sans rien redemander.
#[tokio::test]
async fn the_content_of_a_block_is_listed_on_demand_and_always_in_the_resource() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let (mut session, pair) = stacked(&workspace, server, &media).await?;
    let nest = json!({ "op": "nest", "clip_ids": pair });
    success(&session.call("timeline_edit", nest).await?)?;
    let bare = session.call("media_list", json!({})).await?;
    let full = session
        .call("media_list", json!({ "nested_content": true }))
        .await?;
    let read = session.resource("svarog://project/current").await?;
    session.end().await?;
    let text = read["contents"][0]["text"]
        .as_str()
        .ok_or("ressource sans texte")?;
    let state: Value = serde_json::from_str(text)?;
    let block = |listed: &Value| {
        let rows = listed["media"].as_array().cloned().unwrap_or_default();
        rows.into_iter().find(|row| row.get("nested").is_some())
    };
    let bare = block(success(&bare)?).ok_or("aucun bloc")?;
    let full = block(success(&full)?).ok_or("aucun bloc")?;
    assert!(bare["nested"].get("content").is_none(), "{bare}");
    let tracks = full["nested"]["content"]["tracks"].as_array().map(Vec::len);
    assert_eq!(tracks, Some(2), "{full}");
    let kept = block(&state).ok_or("aucun bloc dans la ressource")?;
    assert_eq!(
        kept["nested"]["content"], full["nested"]["content"],
        "{kept}"
    );
    Ok(())
}
