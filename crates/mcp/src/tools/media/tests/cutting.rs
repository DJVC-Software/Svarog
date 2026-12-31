//! `media_import` qui pose et coupe (SV-474) : une suite d'images de 2 s
//! importée, posée sur « Vidéo » et coupée en ses plans d'un seul appel.

use super::sequencing::frames;
use super::*;

/// Une session ouverte, une piste « Vidéo », et la suite d'images ; `None`
/// sur un poste sans ffmpeg.
pub(super) async fn staged(
    workspace: &Workspace,
) -> Result<Option<(Session, PathBuf)>, Box<dyn StdError>> {
    let Some(dir) = frames(workspace, "plans")? else {
        return Ok(None);
    };
    let mut session = opened(workspace).await?;
    let track = json!({ "op": "add_track", "kind": "video", "name": "Vidéo" });
    success(&session.call("timeline_edit", track).await?)?;
    Ok(Some((session, dir)))
}

/// Les débuts des clips de la timeline, dans l'ordre.
pub(super) async fn starts(session: &mut Session) -> Result<Vec<Value>, Box<dyn StdError>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    let clips = success(&read)?["clips"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(clips.iter().map(|clip| clip["position"].clone()).collect())
}

/// LE CRITÈRE : deux coupes, trois plans bout à bout, leurs identifiants
/// rendus dans l'ordre, l'import rendu à côté ; une transition se pose
/// ensuite sur une coupe.
#[tokio::test]
async fn an_import_with_cuts_lays_one_clip_per_shot_end_to_end() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1",
        "track": "Vidéo", "cuts": ["1.2", "0.4"] });
    let result = session.call("media_import", params).await?;
    let laid = starts(&mut session).await?;
    let fade = json!({ "op": "set_transition", "track": "Vidéo", "at": "0.4",
        "kind": "cross_fade", "duration": "0.2" });
    let faded = session.call("timeline_edit", fade).await?;
    session.end().await?;
    success(&faded)?;
    let answer = success(&result)?;
    assert!(answer["media_id"].is_string(), "{answer}");
    let ids = answer["created_clip_ids"].as_array().map(Vec::len);
    assert_eq!(ids, Some(3), "{answer}");
    assert_eq!(laid, [json!("0/1"), json!("2/5"), json!("6/5")]);
    Ok(())
}

/// Les coupes d'un fichier `cuts.json`, en secondes, à poser plus loin
/// et arrondies à la trame : le fichier d'un rendu se lit tel quel.
#[tokio::test]
async fn cuts_from_a_file_are_read_and_rounded_to_the_frame() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    let cuts = workspace.path().join("cuts.json");
    std::fs::write(&cuts, r#"{"cuts": [0.41, 1.2]}"#)?;
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1",
        "track": "Vidéo", "at": "1", "cuts": cuts.to_string_lossy(), "snap": "frame" });
    let result = session.call("media_import", params).await?;
    let laid = starts(&mut session).await?;
    session.end().await?;
    let snapped = &success(&result)?["snapped"];
    let wanted = json!([
        { "to": "frame", "max_offset": "0", "index": 0 },
        { "to": "frame", "max_offset": "0.01", "index": 1 },
    ]);
    assert_eq!(snapped, &wanted, "{result}");
    assert_eq!(laid, [json!("1/1"), json!("7/5"), json!("11/5")]);
    Ok(())
}

/// `cuts` sans `track` est refusé avant tout import, en nommant `cuts` ;
/// un fichier de coupes mal formé l'est aussi.
#[tokio::test]
async fn cuts_without_a_track_or_from_a_bad_file_are_refused_naming_cuts() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    let bad = workspace.path().join("cuts.json");
    std::fs::write(&bad, r#"{"plans": [1]}"#)?;
    let path = dir.to_string_lossy();
    for params in [
        json!({ "path": path, "cuts": ["1"] }),
        json!({ "path": path, "track": "Vidéo", "cuts": bad.to_string_lossy() }),
    ] {
        let result = session.call("media_import", params.clone()).await?;
        let refused = &result["structuredContent"];
        assert_eq!(
            refused["code"],
            json!("invalid_params"),
            "{params} : {result}"
        );
        assert_eq!(
            refused["details"]["parameter"],
            json!("cuts"),
            "{params} : {result}"
        );
    }
    let laid = starts(&mut session).await?;
    session.end().await?;
    assert_eq!(laid, Vec::<Value>::new());
    Ok(())
}
