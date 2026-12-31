//! Une suite d'images dans un projet (SV-433) : importée par son dossier
//! à la cadence de la timeline, puis retrouvée à la réouverture — son
//! motif n'est le nom d'aucun fichier, et elle n'est pas manquante pour
//! autant.

use std::fs;
use std::process::Command;

use svarog_timeline::{FrameRate, Timecode};

use crate::{TestResult, dir_with_ffmpeg, new_project, service};

/// Tue : un dossier refusé à l'import, lu à une autre cadence que celle
/// de la timeline, ou déclaré manquant au chargement.
#[test]
fn a_frame_folder_imports_at_the_timeline_rate_and_is_found_on_reopening() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("sequence")? else {
        return Ok(());
    };
    let frames = dir.join("frames");
    fs::create_dir_all(&frames)?;
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=64x36:r=25",
        ])
        .args(["-frames:v", "50"])
        .arg(frames.join("%05d.png"))
        .status()?;
    assert!(status.success(), "les images ne s'écrivent pas");
    let path = dir.join("projet.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Suite")?, &path)?;
    let imported = first.import_media(&frames)?;
    let sequence = imported.info.sequence.ok_or("pas une suite")?;
    assert_eq!(
        sequence.rate,
        FrameRate::FPS_25,
        "la cadence de la timeline"
    );
    assert_eq!(imported.info.duration, Timecode::new(2, 1)?);
    first.save()?;
    first.close();
    let mut second = service(&dir)?;
    let report = second.open(&path, &[])?;
    assert_eq!(report.missing, [], "la première image est là");
    let entry = second.media().info(imported.id)?;
    assert_eq!(entry.path, frames.join("%05d.png"));
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
