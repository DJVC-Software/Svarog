//! `timeline_edit` par chemin (SV-430) : le fichier importé au passage,
//! comme par `media_import`, sans appel à part ni durée à calculer.

use super::*;

/// Un projet neuf à 25 i/s, une piste vidéo « Vidéo » posée par
/// `project_new`.
async fn with_a_track(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let mut session = session(workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Chemins",
        "frame_rate": "25/1",
        "resolution": { "width": 1280, "height": 720 },
        "tracks": [{ "kind": "video", "name": "Vidéo" }],
    });
    let created = success(&session.call("project_new", params).await?)?.clone();
    assert_eq!(
        created["created_track_ids"].as_array().map(Vec::len),
        Some(1)
    );
    Ok(session)
}

/// Un `overwrite` sur « Vidéo » en `at`, le fichier `media` entier.
fn whole(media: &Path, at: &str) -> Value {
    let source = json!({ "path": media.to_string_lossy() });
    json!({ "op": "overwrite", "track": "Vidéo", "at": at, "source": source })
}

/// Le critère : un fichier posé par son chemin, sans `media_import`, sans
/// durée — le clip dure tout le média, et l'index le porte.
#[tokio::test]
async fn a_file_placed_by_its_path_is_imported_and_played_whole() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = with_a_track(&workspace).await?;
    let done = success(&session.call("timeline_edit", whole(&media, "0")).await?)?.clone();
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    assert_eq!(done["duration"], json!("5/1"), "{done}");
    assert_eq!(
        listed["media"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    Ok(())
}

/// Le même chemin deux fois dans un lot : un seul média, deux clips.
#[tokio::test]
async fn the_same_path_twice_in_a_batch_is_one_medium() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = with_a_track(&workspace).await?;
    let lot = json!({ "op": "batch", "ops": [whole(&media, "0"), whole(&media, "5")] });
    let done = success(&session.call("timeline_edit", lot).await?)?.clone();
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    assert_eq!(done["created_clip_ids"].as_array().map(Vec::len), Some(2));
    assert_eq!(done["duration"], json!("10/1"), "{done}");
    assert_eq!(
        listed["media"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    Ok(())
}

/// Un chemin hors racines, au rang 1 d'un lot : refusé avant tout accès,
/// sous le rang qui le porte, et rien n'est écrit ni importé.
#[tokio::test]
async fn a_path_outside_the_roots_in_a_batch_names_its_rank() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = with_a_track(&workspace).await?;
    let outside = workspace.outside("ailleurs.mp4");
    let lot = json!({ "op": "batch", "ops": [whole(&media, "0"), whole(&outside, "5")] });
    let refused = refusal(&session.call("timeline_edit", lot).await?)?.clone();
    let page = success(&session.call("timeline_inspect", json!({})).await?)?.clone();
    session.end().await?;

    assert_eq!(refused["code"], json!("batch_failed"), "{refused}");
    assert_eq!(refused["details"]["index"], json!(1), "{refused}");
    let source = &refused["details"]["source"];
    assert_eq!(source["code"], json!("path_outside_roots"), "{refused}");
    assert_eq!(page["clips"], json!([]), "{page}");
    Ok(())
}
