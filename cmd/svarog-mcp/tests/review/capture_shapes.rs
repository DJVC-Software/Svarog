//! Les images de la bibliothèque de transitions (SV-444) : le panneau
//! « Transitions » ouvert, « Volet gauche » lâché sur la coupe de 3 s du
//! projet de test, puis cette transition choisie à l'inspecteur, la
//! vignette « Cercle ouvrant » survolée en train de jouer ; en grande
//! fenêtre et en 1280 × 720. Et le menu du clic droit sur la coupe de
//! 6 s. Ce que `just capture` écrit dans `target/captures/transitions.png`,
//! `transitions-1280.png` et `transitions-menu.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::hand::{answered, release};
use super::paint::Painter;
use super::patience::patiently;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Les deux coupes de V1, telles que leurs prises se nomment.
const CUTS: [&str; 2] = ["Coupe de V1 à 00:00:03.000", "Coupe de V1 à 00:00:06.000"];

/// La fenêtre du projet de test écrite sur `site`, de `screen` points, à la
/// police du poste, peinte par `painter` ; `None` sans ffmpeg.
fn opened(
    (site, tag): (&Site, &str),
    runtime: &Bounded,
    painter: &Painter,
    screen: [f32; 2],
) -> Result<Option<Shown>, Box<dyn StdError>> {
    if !montage::write(site, tag)? {
        return Ok(None);
    }
    let builder = Harness::builder()
        .with_size(vec2(screen[0], screen[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shown.shows(CUTS[0]))?;
    Ok(Some(shown))
}

/// Le panneau, le volet posé et choisi, une vignette survolée, peints dans
/// `picture`.
fn panel(screen: [f32; 2], tag: &str, picture: &str) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(tag)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let Some(mut shown) = opened((&site, tag), &runtime, &painter, screen)? else {
        return Ok(());
    };
    let tab = shown
        .harness
        .get_by_role_and_label(Role::Button, "Transitions");
    tab.click();
    shown.harness.step();
    let tile = shown
        .harness
        .get_by_role_and_label(Role::Button, "Volet gauche");
    let from = tile.rect().center();
    let cut = shown.harness.get_by_label(CUTS[0]).rect().center();
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(cut);
    shown.harness.step();
    release(&mut shown, cut);
    answered(&mut shown)?;
    patiently(&mut shown, |shown| !super::patience::busy(shown))?;
    shown.harness.get_by_label(CUTS[0]).click();
    shown.harness.step();
    patiently(&mut shown, |shown| shown.shows("Retirer la transition"))?;
    let hovered = shown
        .harness
        .get_by_role_and_label(Role::Button, "Cercle ouvrant");
    let hovered = hovered.rect().center();
    shown.harness.hover_at(hovered);
    for _ in 0..4 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_transitions_panel_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    panel(
        [1600.0, 900.0],
        "capture-transitions",
        "../../target/captures/transitions.png",
    )?;
    panel(
        [1280.0, 720.0],
        "capture-transitions-1280",
        "../../target/captures/transitions-1280.png",
    )
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_cut_menu_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-transitions-menu")?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let tag = "capture-transitions-menu";
    let Some(mut shown) = opened((&site, tag), &runtime, &painter, [1600.0, 900.0])? else {
        return Ok(());
    };
    shown.harness.get_by_label(CUTS[1]).click_secondary();
    for _ in 0..4 {
        shown.harness.step();
    }
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/transitions-menu.png");
    painter.paint(&shown.harness).save(&path)?;
    if !shown.shows("Retirer la transition") {
        return Err("le menu de la coupe ne s'est pas ouvert".into());
    }
    Ok(())
}
