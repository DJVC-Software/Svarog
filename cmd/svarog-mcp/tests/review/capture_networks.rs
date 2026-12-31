//! Les préréglages des réseaux dans le panneau d'export (SV-445), en
//! images : le projet de test, en 1920 × 1080, exporté pour `TikTok` —
//! refusé d'abord, le refus du serveur sous le panneau
//! (`target/captures/export-reseaux-refus.png`), puis rendu avec des bandes
//! (`target/captures/export-reseaux.png`). Le fichier écrit est sondé par
//! ffprobe, et la mesure va au journal.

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

/// Ce qu'un rendu du projet de test prend au plus.
const RENDER: Duration = Duration::from_secs(120);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_network_export_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-reseaux")?;
    if !montage::write(&site, "capture-reseaux")? {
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
    let file = site.root.join("Épisode TikTok.mp4");
    typed(&mut shown, &file)?;
    shown.harness.get_by_label("TikTok · 1080 × 1920").click();
    shown.harness.step();
    launched(&mut shown, "échec")?;
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-reseaux-refus.png"))?;
    shown
        .harness
        .get_by_label("Bandes si le cadre diffère")
        .click();
    shown.harness.step();
    launched(&mut shown, "fini")?;
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-reseaux.png"))?;
    probe(&file)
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

/// `Lancer`, puis les images jusqu'à ce que le panneau dise `state`.
fn launched(shown: &mut Shown, state: &str) -> Result<(), Box<dyn StdError>> {
    shown.harness.get_by_label("Lancer").click();
    shown.until_within(RENDER, |shown| shown.shows(state))?;
    shown.harness.run_steps(4);
    Ok(())
}

/// Ce que ffprobe dit de `file`, au journal.
fn probe(file: &Path) -> Result<(), Box<dyn StdError>> {
    let probed = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries"])
        .args(["stream=codec_name,width,height,sample_aspect_ratio,r_frame_rate,sample_rate"])
        .args(["-show_entries", "format=duration,size", "-of", "compact"])
        .arg(file)
        .output()?;
    eprintln!(
        "export TikTok en bandes : {}",
        String::from_utf8_lossy(&probed.stdout)
    );
    Ok(())
}
