//! L'image de la finition de SV-466 : les points d'entrée et de sortie
//! posés sur la règle, de 2 à 5 s, et le menu Montage ouvert, en petite
//! fenêtre ; ce que `just capture` écrit dans
//! `target/captures/montage-menu.png`.

use std::error::Error as StdError;
use std::path::Path;

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Où `just capture` dépose l'image du menu Montage.
const MONTAGE: &str = "../../target/captures/montage-menu.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_montage_menu_and_points_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-montage")?;
    if !montage::write(&site, "capture-montage")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Voix")?;
    let mut key = |modifiers, key| {
        shown.harness.key_press_modifiers(modifiers, key);
        shown.harness.step();
    };
    for _ in 0..2 {
        key(Modifiers::SHIFT, Key::ArrowRight);
    }
    key(Modifiers::NONE, Key::I);
    for _ in 0..3 {
        key(Modifiers::SHIFT, Key::ArrowRight);
    }
    key(Modifiers::NONE, Key::O);
    shown.harness.get_by_label("Montage").click();
    shown.harness.run_steps(3);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(MONTAGE);
    painter.paint(&shown.harness).save(&path)
}
