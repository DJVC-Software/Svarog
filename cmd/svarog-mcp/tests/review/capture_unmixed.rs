//! La carte Son du panneau d'export (SV-484), en image : le projet de
//! test, une piste Musique ajoutée sous la voix, « Sans musique » et
//! « Pistes séparées » cochés, puis le rendu fini, ses pistes séparées
//! listées (`target/captures/export-sans-musique.png`).

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;
use svarog_timeline::TrackKind;

use super::paint::Painter;
use super::shared_export::unfold;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du projet de test et de ses pistes prend au plus.
const RENDER: Duration = Duration::from_secs(240);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_export_without_music_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-sans-musique")?;
    if !montage::write(&site, "capture-sans-musique")? {
        return Ok(());
    }
    with_music(&site.project())?;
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
    typed(&mut shown, &site.root.join("Épisode sans musique.mp4"))?;
    shown.harness.get_by_label("YouTube · 1080p").click();
    for label in ["Sans musique", "Pistes séparées"] {
        let boxed = egui::accesskit::Role::CheckBox;
        shown.harness.get_by_role_and_label(boxed, label).click();
        shown.harness.step();
    }
    shown.harness.get_by_label("Lancer").click();
    shown.until_within(RENDER, |shown| shown.shows("fini"))?;
    shown.harness.run_steps(4);
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-sans-musique.png"))?;
    Ok(())
}

/// Une piste Musique sous la voix, qui rejoue son clip.
fn with_music(project: &Path) -> Result<(), Box<dyn StdError>> {
    montage::rewrite(project, |timeline| {
        let voice = timeline
            .tracks()
            .iter()
            .find(|track| track.name == "Voix")
            .ok_or("piste Voix absente")?;
        let mut clip = voice
            .clips()
            .values()
            .next()
            .ok_or("voix sans clip")?
            .clone();
        let music = timeline.add_track(TrackKind::Audio, "Musique")?;
        clip.id = timeline.fresh()?;
        timeline.add_clip(music, clip)?;
        Ok(())
    })
}

/// `file` tapé dans le champ `Fichier`.
fn typed(shown: &mut Shown, file: &Path) -> Result<(), Box<dyn StdError>> {
    let field = egui::accesskit::Role::TextInput;
    let written = file.to_str().ok_or("chemin hors UTF-8")?;
    shown
        .harness
        .get_by_role_and_label(field, "Fichier")
        .focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(field, "Fichier")
        .type_text(written);
    shown.harness.step();
    Ok(())
}
