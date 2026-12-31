//! Les refus de `transform.follow` : chacun typé, aucun n'écrit rien.

use std::fs;
use std::path::Path;

use super::*;

/// Le code du refus de `follow` sur `clip`.
async fn refusal(
    session: &mut Session,
    clip: &Value,
    asked: Value,
) -> Result<Value, Box<dyn StdError>> {
    let answer = follow(session, clip, asked).await?;
    assert_eq!(answer["isError"], json!(true), "{answer}");
    Ok(answer["structuredContent"]["code"].clone())
}

/// Chaque demande fautive et le code de son refus : les fichiers faux
/// écrits sous `dir`, le bon suivi à `path`.
fn cases(dir: &Path, path: &Path) -> Result<Vec<(Value, &'static str)>, Box<dyn StdError>> {
    let outside = std::env::temp_dir().join("svarog-absent-hors-racine.json");
    let malformed = dir.join("faux.json");
    fs::write(&malformed, r#"{"fps": 25, "keys": []}"#)?;
    let beyond = dir.join("dehors.json");
    let off = json!({ "fps": 25, "frames": [{ "f": 0, "boxes": [{ "x": 90, "y": 0, "w": 20, "h": 5 }] }] });
    fs::write(&beyond, off.to_string())?;
    Ok(vec![
        (json!({ "track_file": outside }), "path_outside_roots"),
        (json!({ "track_file": malformed }), "invalid_track_file"),
        (json!({ "track_file": beyond }), "track_out_of_bounds"),
        (
            json!({ "track_file": path, "id": "absent" }),
            "no_tracked_subject",
        ),
        (
            json!({ "track_file": path, "punch_in": { "cue": 1 } }),
            "unknown_subtitles",
        ),
        (
            json!({ "track_file": path, "zone": { "x": 95, "y": 0, "w": 10, "h": 10 } }),
            "invalid_params",
        ),
        (
            json!({ "track_file": path, "media_id": "999999" }),
            "invalid_params",
        ),
    ])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_faulty_follow_is_refused_with_its_code_and_writes_nothing() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let path = track_file(workspace.path())?;
    let cases = cases(workspace.path(), &path)?;
    for (asked, code) in cases {
        assert_eq!(refusal(&mut session, &clip, asked).await?, json!(code));
    }
    let both = json!({ "op": "set_clip", "clip_id": clip,
        "transform": { "x": 10, "follow": { "track_file": path } } });
    let answer = session.call("timeline_edit", both).await?;
    assert_eq!(
        answer["structuredContent"]["code"],
        json!("exclusive_params"),
        "{answer}"
    );
    let page = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert!(
        page["structuredContent"]["clips"][0]
            .get("transform")
            .is_none(),
        "{page}"
    );
    Ok(())
}
