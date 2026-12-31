//! La carte Master du panneau d'export (SV-475), en image : le projet de
//! test, le préréglage `TikTok` choisi, le bouton des réseaux pressé — un
//! seul `audio_edit` `master_set`, relu dans les champs à −14 et −1 —,
//! puis rendu en bandes (`target/captures/export-master.png`). La sonie et
//! la crête vraie du fichier écrit vont au journal, mesurées par
//! `ebur128`.

// La mesure se lit dans le journal de la capture.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::shared_export::unfold;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu mesuré du projet de test prend au plus.
const RENDER: Duration = Duration::from_secs(240);
/// Le bouton de la carte.
const NETWORK: &str = "Réseaux : −14 LUFS · −1 dBTP";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_master_card_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-master")?;
    if !montage::write(&site, "capture-master")? {
        return Ok(());
    }
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    unfold(&mut shown)?;
    let file = site.root.join("Épisode maître.mp4");
    typed(&mut shown, &file)?;
    shown.harness.get_by_label("TikTok · 1080 × 1920").click();
    shown
        .harness
        .get_by_label("Bandes si le cadre diffère")
        .click();
    shown.harness.step();
    shown.harness.get_by_label(NETWORK).click();
    shown.until(|shown| shown.harness.query_all_by_value("−14,0").next().is_some())?;
    shown.harness.get_by_label("Lancer").click();
    shown.until_within(RENDER, |shown| shown.shows("fini"))?;
    shown.harness.run_steps(4);
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-master.png"))?;
    measure(&file)
}

/// `file` tapé dans le champ `Fichier`.
fn typed(shown: &mut Shown, file: &Path) -> Result<(), Box<dyn StdError>> {
    let field = egui::accesskit::Role::TextInput;
    shown
        .harness
        .get_by_role_and_label(field, "Fichier")
        .focus();
    shown.harness.step();
    let written = file.to_str().ok_or("chemin hors UTF-8")?;
    shown
        .harness
        .get_by_role_and_label(field, "Fichier")
        .type_text(written);
    shown.harness.step();
    Ok(())
}

/// La sonie intégrée et la crête vraie de `file`, au journal.
fn measure(file: &Path) -> Result<(), Box<dyn StdError>> {
    let measured = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()?;
    let said = String::from_utf8_lossy(&measured.stderr);
    let summary: Vec<&str> = said
        .lines()
        .skip_while(|line| !line.contains("Summary:"))
        .filter(|line| line.contains("I:") || line.contains("Peak:"))
        .collect();
    eprintln!("export TikTok sous master : {}", summary.join(" ; "));
    Ok(())
}
