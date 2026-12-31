//! La courbe de rétention d'un post (SV-464) : « Importer la courbe… »
//! dans sa fiche relie le fichier que le sélecteur rend à ce post, en
//! montre les décrochages, et la garde dans le cache de Diffusion.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui_kittest::kittest::Queryable;
use serde_json::Value;

use super::TestResult;
use super::analysis::{folder, open, opened};
use super::memo::Jar;

/// Une courbe de 30 s qui perd 2 % par seconde, et 8 % de plus
/// pendant la douzième.
fn written(dir: &Path) -> std::io::Result<PathBuf> {
    let mut text = String::from("Seconde;Restants (%)\n");
    let mut held = 100.0_f64;
    for second in 0..=30 {
        let _ = writeln!(text, "{second};{}", format!("{held:.1}").replace('.', ","));
        held *= if second == 12 { 0.92 } else { 0.98 };
    }
    let file = dir.join("courbe.csv");
    fs::write(&file, text)?;
    Ok(file)
}

#[test]
fn the_curve_the_picker_gives_joins_the_open_post_and_shows_its_drops() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("courbe-bouton")?;
    let jar = Jar::default();
    let (mut harness, _runtime) = opened(40, &dir, &jar)?;
    let csv = written(&dir)?;
    let zenity = dir.join("zenity");
    fs::write(&zenity, format!("#!/bin/sh\necho '{}'\n", csv.display()))?;
    fs::set_permissions(&zenity, fs::Permissions::from_mode(0o755))?;
    harness.state_mut().pick_curves_with(zenity);
    open(&mut harness)?;
    let button = "Importer la courbe…";
    harness.get_by_label(button).scroll_to_me();
    harness.run();
    harness.get_by_label(button).click();
    let said = "courbe.csv : 30 secondes lues.";
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness.query_by_label(said).is_none() && Instant::now() < deadline {
        harness.run();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(harness.query_by_label(said).is_some());
    assert!(
        harness
            .query_by_label("0:12 · −6 points en une seconde")
            .is_some()
    );
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    let curves = file["archive"]["curves"]
        .as_object()
        .ok_or("pas de courbes")?;
    assert_eq!(curves.len(), 1);
    fs::remove_dir_all(&dir)?;
    Ok(())
}
