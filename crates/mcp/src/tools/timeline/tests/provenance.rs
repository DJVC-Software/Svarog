//! D'où vient la vidéo, par le protocole (SV-439) : le filigrane d'une
//! autre plateforme lu dans les métadonnées d'un média, et l'originalité
//! jugée sur les posts publiés que Diffusion écrit à côté du fichier de
//! prévision. Les médias sont faits par `ffmpeg -f lavfi`, leurs
//! métadonnées posées par `-metadata`.

use std::fs;
use std::path::{Path, PathBuf};

use svarog_timeline::Timecode;

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted};
use super::*;

/// Un plan vidéo de deux secondes dans `dir`, les métadonnées `tags`
/// (`clé=valeur`, `:s:v` pour le flux) posées.
fn shot(
    ffmpeg: &Path,
    dir: &Path,
    name: &str,
    tags: &[&str],
) -> Result<PathBuf, Box<dyn StdError>> {
    let out = dir.join(name);
    let mut command = std::process::Command::new(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
    ]);
    command.args(["testsrc=size=108x192:rate=25:duration=2", "-c:v", "mpeg4"]);
    for tag in tags {
        let (key, value) = tag.split_once('=').ok_or("étiquette")?;
        command.arg(key).arg(value);
    }
    let status = command.arg(&out).status()?;
    if !status.success() {
        return Err(format!("génération du plan : {status}").into());
    }
    Ok(out)
}

/// Les conseils du projet de test où `shot` est posé, le fichier des
/// posts publiés `published` écrit s'il y en a un.
async fn advised(
    machine: &Machine,
    workspace: &Workspace,
    shot: &Path,
    published: Option<Value>,
) -> Result<Value, Box<dyn StdError>> {
    let forecasts = workspace.path().join("prevision.json");
    if let Some(published) = published {
        fs::write(workspace.path().join("publies.json"), published.to_string())?;
    }
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server.with_forecasts(forecasts));
    mounted(&mut session, workspace, vec![laid("Vidéo", "0", shot, "2")]).await?;
    let aimed = json!({ "checks": true, "network": "tiktok" });
    let result = session.call("timeline_inspect", aimed).await?;
    session.end().await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    let advice = result["structuredContent"]["advice"].clone();
    Ok(advice)
}

/// Le conseil de `code`.
fn tip<'a>(advice: &'a Value, code: &str) -> Result<&'a Value, Box<dyn StdError>> {
    let tips = advice.as_array().ok_or("advice")?;
    Ok(tips
        .iter()
        .find(|tip| tip["code"] == code)
        .ok_or(code.to_owned())?)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_handler_of_a_youtube_download_is_told_as_a_watermark() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let handler = "-metadata:s:v:0=handler_name=ISO Media file produced by Google Inc.";
    let video = shot(machine.ffmpeg(), workspace.path(), "plan.mp4", &[handler])?;
    let advice = advised(&machine, &workspace, &video, None).await?;
    let watermark = tip(&advice, "watermark")?;
    assert_eq!(watermark["verdict"], json!("review"), "{advice}");
    assert_eq!(watermark["clip_ids"].as_array().map(Vec::len), Some(1));
    let note = watermark["note"].as_str().unwrap_or_default();
    assert!(note.contains("YouTube"), "{note}");
    assert_eq!(tip(&advice, "originality")?["verdict"], json!("unknown"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_plain_lavfi_shot_carries_no_trace_of_a_platform() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let video = shot(machine.ffmpeg(), workspace.path(), "plan.mp4", &[])?;
    let advice = advised(&machine, &workspace, &video, None).await?;
    assert_eq!(
        tip(&advice, "watermark")?["verdict"],
        json!("ok"),
        "{advice}"
    );
    Ok(())
}

/// Le fichier publié réimporté tel quel : son identité, celle que
/// Diffusion écrit (`taille:début:fin`), est celle du média.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_published_file_laid_again_is_told_as_a_repost() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let video = shot(machine.ffmpeg(), workspace.path(), "final.mp4", &[])?;
    let print = svarog_media::fingerprint(&video, Timecode::ZERO)?;
    let published = json!({ "posts": [{
        "network": "Instagram", "day": "12/12/2026",
        "print": format!("{}:{}:{}", print.size, print.head, print.tail),
    }]});
    let advice = advised(&machine, &workspace, &video, Some(published)).await?;
    let originality = tip(&advice, "originality")?;
    assert_eq!(originality["verdict"], json!("review"), "{advice}");
    assert_eq!(originality["clip_ids"].as_array().map(Vec::len), Some(1));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_post_from_the_open_project_is_told_as_a_repost() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let video = shot(machine.ffmpeg(), workspace.path(), "plan.mp4", &[])?;
    let project = workspace.path().join("mix.svarog");
    let published = json!({ "posts": [
        { "network": "TikTok", "day": "12/12/2026", "project": project.to_string_lossy() },
        { "network": "TikTok", "day": "13/12/2026", "project": "/ailleurs/autre.svarog" },
    ]});
    let advice = advised(&machine, &workspace, &video, Some(published)).await?;
    let originality = tip(&advice, "originality")?;
    assert_eq!(originality["verdict"], json!("review"), "{advice}");
    let note = originality["note"].as_str().unwrap_or_default();
    assert!(note.contains("12/12/2026"), "{note}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_montage_unlike_the_published_posts_is_original() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let video = shot(machine.ffmpeg(), workspace.path(), "plan.mp4", &[])?;
    let published = json!({ "posts": [
        { "network": "TikTok", "day": "13/12/2026", "project": "/ailleurs/autre.svarog",
          "print": "1:00:00" },
    ]});
    let advice = advised(&machine, &workspace, &video, Some(published)).await?;
    assert_eq!(
        tip(&advice, "originality")?["verdict"],
        json!("ok"),
        "{advice}"
    );
    Ok(())
}
