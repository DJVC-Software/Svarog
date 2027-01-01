//! Les blocs imbriqués par le protocole (SV-525) : `timeline_edit nest`
//! fait un bloc en un pas, `media_list` dit son nom et son pré-rendu,
//! l'export l'attend, `unnest` rend les clips, et un lot refuse l'un et
//! l'autre.
//!
//! Le pré-rendu réel passe par la file du poste (`Machine`) ; sans ffmpeg,
//! les épreuves rendent `Ok(())`, sous `SVAROG_REQUIRE_FFMPEG` une erreur.

use std::time::Duration;

use super::*;
use crate::testing::Machine;

/// Une session sur un projet à deux pistes vidéo, une seconde du média
/// sur chacune, et les deux clips.
pub(super) async fn stacked(
    workspace: &Workspace,
    server: crate::server::SvarogServer,
    media: &Path,
) -> Result<(Session, [String; 2]), Box<dyn StdError>> {
    let mut session = Session::serve(server);
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Blocs", "frame_rate": "25/1",
        "resolution": { "width": 320, "height": 240 },
        "tracks": [{ "kind": "video", "name": "V1" }, { "kind": "video", "name": "V2" }],
    });
    success(&session.call("project_new", params).await?)?;
    let mut clips = Vec::new();
    for (track, at) in [("V1", "0"), ("V2", "3/5")] {
        let source = json!({ "path": media.to_string_lossy(), "duration": "1" });
        let op = json!({ "op": "overwrite", "track": track, "at": at, "source": source });
        let done = success(&session.call("timeline_edit", op).await?)?.clone();
        let clip = done["created_clip_ids"][0].as_str().ok_or("clip absent")?;
        clips.push(clip.to_owned());
    }
    let clips: [String; 2] = clips.try_into().map_err(|_| "deux clips")?;
    Ok((session, clips))
}

/// La ligne `nested` du bloc dans `media_list`, une fois dans l'état
/// `state`, dans les trente secondes.
pub(super) async fn nested(session: &mut Session, state: &str) -> Result<Value, Box<dyn StdError>> {
    for _ in 0..300 {
        let listed = session.call("media_list", json!({})).await?;
        let rows = success(&listed)?["media"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let block = rows.into_iter().find(|row| row.get("nested").is_some());
        if let Some(row) = block.filter(|row| row["nested"]["state"] == json!(state)) {
            return Ok(row);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(format!("aucun bloc {state}").into())
}

/// LE CRITÈRE : deux clips de deux pistes deviennent un bloc en un pas,
/// que `media_list` nomme et dont le pré-rendu aboutit ; le défaire rend
/// les deux clips.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clips_become_one_block_rendered_in_the_background() -> TestResult {
    let (Some(media), Some(machine)) = (
        fixture("testsrc-720p-noaudio-5s.mp4")?,
        Machine::detect().await?,
    ) else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let (mut session, clips) = stacked(&workspace, server, &media).await?;
    let nest = json!({ "op": "nest", "clip_ids": clips });
    let done = success(&session.call("timeline_edit", nest).await?)?.clone();
    let row = nested(&mut session, "ready").await?;
    let undone = session.call("timeline_undo", json!({})).await?;
    let page = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(
        done["created_clip_ids"].as_array().map(Vec::len),
        Some(1),
        "{done}"
    );
    assert_eq!(done["duration"], json!("8/5"), "{done}");
    assert_eq!(row["file_name"], json!("Bloc 1"), "{row}");
    assert_eq!(row["duration"], json!("8/5"), "{row}");
    assert_eq!(success(&undone)?["undone"], json!(["nest"]), "{undone}");
    let left = success(&page)?["clips"].as_array().map(Vec::len);
    assert_eq!(left, Some(2), "{page}");
    Ok(())
}

/// LE CRITÈRE : l'export refuse un bloc sans pré-rendu, qu'il nomme ;
/// `unnest` rend les clips sous des identifiants neufs, en un pas ; un
/// lot refuse `nest`.
#[tokio::test]
async fn export_waits_for_a_block_and_unnest_gives_the_clips_back() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let (mut session, clips) = stacked(&workspace, server, &media).await?;
    let batch = json!({ "op": "batch", "ops": [{ "op": "nest", "clip_ids": clips }] });
    let batched = session.call("timeline_edit", batch).await?;
    let nest = json!({ "op": "nest", "clip_ids": clips });
    let done = success(&session.call("timeline_edit", nest).await?)?.clone();
    let block = done["created_clip_ids"][0].clone();
    let output = workspace.path().join("sortie.mp4");
    let render = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let started = session.call("render_start", render).await?;
    let unnest = json!({ "op": "unnest", "clip_id": block });
    let back = success(&session.call("timeline_edit", unnest).await?)?.clone();
    session.end().await?;
    let refused = refusal(&batched)?;
    assert_eq!(
        refused["details"]["source"]["code"],
        json!("nest_in_batch"),
        "{refused}"
    );
    let refused = refusal(&started)?;
    assert_eq!(refused["code"], json!("nest_pending"), "{refused}");
    let pieces = back["created_clip_ids"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(pieces.len(), 2, "{back}");
    assert!(
        pieces
            .iter()
            .all(|piece| !clips.iter().any(|clip| piece == clip))
    );
    assert_eq!(
        back["history_position"],
        json!(done["history_position"].as_u64().map(|rank| rank + 1))
    );
    Ok(())
}
