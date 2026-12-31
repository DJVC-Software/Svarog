//! Le marquage synthétique d'un média, sur un vrai répertoire : chaque
//! place qui marque, et ce qui ne marque rien.

use std::fs;
use std::path::Path;

use crate::roots::Roots;
use crate::testing::{TestResult, Workspace};

use super::synthetic;

/// Les racines d'un test : son seul répertoire de travail.
fn roots(workspace: &Workspace) -> Result<Roots, Box<dyn std::error::Error>> {
    Ok(Roots::declare(&[workspace.path().to_path_buf()])?)
}

/// Écrit `text` en `path`, ses dossiers créés.
fn written(path: &Path, text: &str) -> TestResult {
    fs::create_dir_all(path.parent().ok_or("sans dossier")?)?;
    fs::write(path, text)?;
    Ok(())
}

#[test]
fn a_media_with_a_neighbour_json_saying_synthetic_is_marked() -> TestResult {
    let workspace = Workspace::new()?;
    let media = workspace.path().join("voix").join("N1.wav");
    written(&media, "")?;
    let roots = roots(&workspace)?;
    assert!(!synthetic(&media, &roots));
    written(
        &media.with_extension("json"),
        r#"{"synthetic": true, "tool": "blender"}"#,
    )?;
    assert!(synthetic(&media, &roots));
    Ok(())
}

/// Une suite d'images se marque par son dossier, et un dossier plus haut
/// marque tout ce qu'il contient.
#[test]
fn a_folder_marking_is_inherited_by_what_it_holds() -> TestResult {
    let workspace = Workspace::new()?;
    let plans = workspace.path().join("ep12").join("plans");
    let frames = plans.join("p1").join("%05d.png");
    let roots = roots(&workspace)?;
    written(&plans.join("p1").join("00001.png"), "")?;
    written(&plans.join("p1.json"), r#"{"synthetic": true}"#)?;
    assert!(synthetic(&frames, &roots));
    let other = plans.join("p2").join("%05d.png");
    assert!(!synthetic(&other, &roots));
    written(
        &workspace.path().join("ep12").join("plans.json"),
        r#"{"synthetic": true}"#,
    )?;
    assert!(synthetic(&other, &roots));
    Ok(())
}

/// Ni `false`, ni une chaîne, ni un fichier qui n'est pas du JSON ne
/// marquent.
#[test]
fn a_marking_that_does_not_say_true_marks_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let media = workspace.path().join("N1.wav");
    let roots = roots(&workspace)?;
    for text in [
        r#"{"synthetic": false}"#,
        r#"{"synthetic": "true"}"#,
        "pas du json",
    ] {
        written(&media.with_extension("json"), text)?;
        assert!(!synthetic(&media, &roots), "{text}");
    }
    Ok(())
}

/// Un marquage hors des racines n'est pas lu : la remontée s'arrête à la
/// racine.
#[test]
fn a_marking_outside_the_roots_is_not_read() -> TestResult {
    let workspace = Workspace::new()?;
    let inner = workspace.path().join("racine");
    let media = inner.join("N1.wav");
    written(&media, "")?;
    written(
        &workspace.path().join("racine.json"),
        r#"{"synthetic": true}"#,
    )?;
    let roots = Roots::declare(&[inner])?;
    assert!(!synthetic(&media, &roots));
    Ok(())
}
