//! La carte Couverture du panneau d'export (SV-488), en images : le projet
//! de test exporté pour `TikTok` en bandes, « Couverture » cochée et un
//! titre tapé, son aperçu sur l'image du moniteur
//! (`target/captures/export-couverture.png`) ; puis le rendu fini, la
//! couverture nommée sous le fichier (`export-couverture-fini.png`), et
//! l'image que le serveur a écrite, recopiée (`couverture.png`).

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_render::FontIndex;
use svarog_review::SystemFont;

use super::capture_transform::shots;
use super::paint::Painter;
use super::patience::patiently;
use super::shared_export::unfold;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du projet de test prend au plus.
const RENDER: Duration = Duration::from_secs(240);

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_cover_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-couverture")?;
    if !montage::write(&site, "capture-couverture")? {
        return Ok(());
    }
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        // Plus haute que 900 : la carte ouverte et le rendu fini passent
        // le bas d'un écran de 1600 × 900, où le panneau ne défile pas.
        .with_size(vec2(1600.0, 1050.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.draw_titles(Arc::new(FontIndex::detect()));
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    let file = site.root.join("Épisode couverture.mp4");
    covered(&mut shown, &file)?;
    shown.harness.run_steps(4);
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-couverture.png"))?;
    shown.harness.get_by_label("Lancer").click();
    shown.until_within(RENDER, |shown| shown.shows("fini"))?;
    shown.harness.run_steps(4);
    painter
        .paint(&shown.harness)
        .save(&captures.join("export-couverture-fini.png"))?;
    let written = site.root.join("Épisode couverture.cover.png");
    fs::copy(written, captures.join("couverture.png"))?;
    Ok(())
}

/// Le panneau ouvert pour `TikTok` en bandes vers `file`, « Couverture »
/// cochée et un titre tapé.
fn covered(shown: &mut Shown, file: &Path) -> Result<(), Box<dyn StdError>> {
    unfold(shown)?;
    typed(shown, "Fichier", file.to_str().ok_or("chemin hors UTF-8")?);
    shown.harness.get_by_label("TikTok · 1080 × 1920").click();
    shown
        .harness
        .get_by_label("Bandes si le cadre diffère")
        .click();
    shown
        .harness
        .get_by_role_and_label(Role::CheckBox, "Couverture")
        .click();
    shown.harness.step();
    typed(shown, "Titre", "Trois astuces de montage");
    Ok(())
}

/// `text` tapé dans le champ `label`.
fn typed(shown: &mut Shown, label: &str, text: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    shown.harness.step();
}
