//! Un média généré dans un projet (SV-512, ADR 0021) : posé comme une
//! recette, monté avant tout fichier, puis servi depuis le cache du
//! projet — et encore servi à la réouverture, sur un poste où aucune
//! extension ne le régénérerait : le projet n'en connaît que la recette.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use svarog_media::Produced;
use svarog_media::generated::{Output, Recipe};
use svarog_timeline::{FrameRate, Timecode};

use crate::{TestResult, dir_with_ffmpeg, new_project, service, temp_dir};

fn curve() -> Result<Recipe, Box<dyn std::error::Error>> {
    Ok(Recipe {
        extension: "graphes".to_owned(),
        generator: "courbe".to_owned(),
        output: Output::VideoAlpha,
        values: BTreeMap::from([("title".to_owned(), serde_json::json!("Loyers"))]),
        duration: Timecode::new(2, 1)?,
        frame_rate: FrameRate::FPS_25,
        width: 64,
        height: 36,
    })
}

/// Cinquante images de 64 × 36 dans `frames`, comme un générateur.
fn written(frames: &Path) -> TestResult {
    fs::create_dir_all(frames)?;
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .args(["testsrc=s=64x36:r=25", "-frames:v", "50"])
        .arg(frames.join("%05d.png"))
        .status()?;
    assert!(status.success(), "les images ne s'écrivent pas");
    Ok(())
}

/// Tue : une recette qui n'entre pas au catalogue de la timeline tant
/// qu'elle n'a pas de fichier — aucun clip ne pourrait la citer.
#[test]
fn a_posed_recipe_has_the_shape_of_its_recipe_before_any_file() -> TestResult {
    let dir = temp_dir("generated-posed")?;
    let mut project = service(&dir)?;
    project.new_project(new_project("Recette")?, &dir.join("projet.svarog"))?;
    let id = project.pose_recipe(curve()?)?;
    let promised = project
        .media()
        .index()
        .media_ref(id)
        .ok_or("pas au catalogue")?;
    assert_eq!(promised.duration, Timecode::new(2, 1)?);
    assert!(promised.has_video);
    assert_eq!(promised.frame_rate, Some(FrameRate::FPS_25));
    assert!(project.media().info(id).is_err(), "aucune entrée encore");
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : un fichier adopté qui ne devient pas l'entrée du média, ou qui
/// se perd à la réouverture d'un projet dont aucune extension n'est là.
#[test]
fn a_generated_folder_is_served_again_after_reopening_without_its_extension() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("generated-served")? else {
        return Ok(());
    };
    let path = dir.join("projet.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Généré")?, &path)?;
    let id = first.pose_recipe(curve()?)?;
    let frames = first.generated_dir()?.join("cle-essai");
    written(&frames)?;
    let report = first.adopt_generated(
        id,
        Produced {
            path: &frames,
            key: "cle-essai",
        },
    )?;
    assert_eq!(
        report.id, id,
        "le fichier prend l'identifiant de la recette"
    );
    assert_eq!(report.info.duration, Timecode::new(2, 1)?);
    first.save()?;
    first.close();
    let mut second = service(&dir)?;
    let opened = second.open(&path, &[])?;
    assert_eq!(opened.missing, [], "le cache voyage avec le projet");
    assert_eq!(second.media().info(id)?.path, frames.join("%05d.png"));
    let generated = second
        .media()
        .index()
        .generated(id)
        .ok_or("recette perdue")?;
    assert_eq!(generated.served.as_deref(), Some("cle-essai"));
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : une pose qui ne s'inscrit pas dans l'historique, ou dont le
/// retour laisse le média au catalogue (SV-518).
#[test]
fn undoing_a_pose_withdraws_the_recipe_and_redoing_it_poses_it_again() -> TestResult {
    let dir = temp_dir("generated-pose-undo")?;
    let mut project = service(&dir)?;
    project.new_project(new_project("Pose")?, &dir.join("projet.svarog"))?;
    let id = project.pose_recipe(curve()?)?;
    let note = project.command(|editor| {
        editor.undo()?;
        Ok(editor.undone_annex().map(str::to_owned))
    })?;
    assert_eq!(project.restore_recipe(&note.ok_or("aucune annexe")?)?, id);
    assert!(project.media().index().generated(id).is_none(), "retirée");
    let note = project.command(|editor| {
        editor.redo()?;
        Ok(editor.redone_annex().map(str::to_owned))
    })?;
    project.restore_recipe(&note.ok_or("aucune annexe")?)?;
    let back = project.media().index().generated(id).ok_or("pas reposée")?;
    assert_eq!(back.recipe, curve()?);
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
