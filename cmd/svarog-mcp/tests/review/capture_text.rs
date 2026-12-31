//! L'image du panneau « Textes » et du texte pris sur le moniteur
//! (SV-426) : le panneau ouvert à gauche, ses modèles en vignettes ; le
//! calque « Titre » du projet de test choisi sur la timeline, son bloc
//! encadré sur l'image avec sa poignée de coin. Ce que `just capture`
//! écrit dans `target/captures/textes.png` ; et la carte « Animation »
//! (SV-427), dans `animation.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::capture_title::on_titles;
use super::capture_transform::shots;
use super::hand::{press, release};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shared_title::button;
use super::shown::Shown;
use super::{Bounded, Site, montage};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_text_panel_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-textes")?;
    if !montage::write(&site, "capture-textes")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    button(&mut shown, "Textes")?;
    let at = on_titles(&shown)?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    answered(&mut shown)?;
    patiently(&mut shown, |shown| shown.shows("Bloc du texte"))?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = "../../target/captures/textes.png";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// La carte « Animation » d'un titre (SV-427) : « Pop » choisi à l'entrée,
/// écrit par le serveur et relu, la vignette « Monter » de la sortie
/// survolée en train de jouer. Ce que `just capture` écrit dans
/// `target/captures/animation.png`.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_animation_card_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-animation")?;
    if !montage::write(&site, "capture-animation")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1400.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    let at = on_titles(&shown)?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    answered(&mut shown)?;
    patiently(&mut shown, |shown| shown.shows("Entrée : Pop"))?;
    let before = shots(&shown);
    button(&mut shown, "Entrée : Pop")?;
    patiently(&mut shown, |shown| shots(shown) > before)?;
    answered(&mut shown)?;
    let hovered = shown
        .harness
        .get_by_label("Sortie : Monter")
        .rect()
        .center();
    shown.harness.hover_at(hovered);
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = "../../target/captures/animation.png";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}
