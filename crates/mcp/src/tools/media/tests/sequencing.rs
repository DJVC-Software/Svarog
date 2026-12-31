//! Une suite d'images par le protocole (SV-433) : `media_import` à la
//! cadence donnée, `timeline_edit` par le motif à celle de la timeline,
//! le trou nommé par son numéro, la cadence refusée pour un fichier.

use super::*;

/// Quarante-huit images de 64 × 36 en `<workspace>/<name>/00001.png…`,
/// ou `None` sur un poste sans ffmpeg.
pub(super) fn frames(
    workspace: &Workspace,
    name: &str,
) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let dir = workspace.path().join(name);
    std::fs::create_dir_all(&dir)?;
    let status = process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x36:r=24",
        ])
        .args(["-frames:v", "48"])
        .arg(dir.join("%05d.png"))
        .status()?;
    if !status.success() {
        return Err("les images ne s'écrivent pas".into());
    }
    Ok(Some(dir))
}

#[tokio::test]
async fn a_frame_folder_imports_as_a_video_at_the_given_rate() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(dir) = frames(&workspace, "frames")? else {
        return Ok(());
    };
    let mut session = opened(&workspace).await?;
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1" });
    let result = session.call("media_import", params).await?;
    let report = success(&result)?.clone();
    session.end().await?;

    let info = &report["info"];
    assert_eq!(info["duration_display"], json!("00:00:02.000"), "{info}");
    assert_eq!(info["streams"][0]["frame_rate"], json!("24/1"), "{info}");
    assert_eq!(info["streams"][0]["height"], json!(36), "{info}");
    Ok(())
}

/// Sans `media_import` : le motif posé par `timeline_edit` se lit à la
/// cadence de la timeline, 25 i/s — quarante-huit images, 48/25 s.
#[tokio::test]
async fn a_pattern_placed_by_its_path_plays_at_the_timeline_rate() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(dir) = frames(&workspace, "frames")? else {
        return Ok(());
    };
    let mut session = opened(&workspace).await?;
    let track = json!({ "op": "add_track", "kind": "video", "name": "Vidéo" });
    success(&session.call("timeline_edit", track).await?)?;
    let source = json!({ "path": dir.join("%05d.png").to_string_lossy() });
    let placed = json!({ "op": "overwrite", "track": "Vidéo", "at": "0", "source": source });
    let done = success(&session.call("timeline_edit", placed).await?)?.clone();
    session.end().await?;

    assert_eq!(done["duration"], json!("48/25"), "{done}");
    Ok(())
}

#[tokio::test]
async fn a_missing_image_is_refused_with_its_number() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(dir) = frames(&workspace, "frames")? else {
        return Ok(());
    };
    std::fs::remove_file(dir.join("00030.png"))?;
    let mut session = opened(&workspace).await?;
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1" });
    let result = session.call("media_import", params).await?;
    let refused = refusal(&result)?.clone();
    session.end().await?;

    let gap = &refused["details"]["source"]["details"]["source"];
    assert_eq!(gap["code"], json!("sequence_gap"), "{refused}");
    assert_eq!(gap["details"]["missing"], json!(30), "{refused}");
    Ok(())
}

/// Un fichier porte sa cadence : en donner une est une erreur de
/// l'agent, dite avant toute sonde.
#[tokio::test]
async fn a_frame_rate_for_a_file_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let params = json!({
        "path": workspace.path().join("clip.mp4").to_string_lossy(),
        "frame_rate": "24/1",
    });
    let result = session.call("media_import", params).await?;
    let refused = refusal(&result)?.clone();
    session.end().await?;

    assert_eq!(refused["code"], json!("invalid_frame_rate"), "{refused}");
    assert_eq!(
        refused["details"]["parameter"],
        json!("frame_rate"),
        "{refused}"
    );
    Ok(())
}
