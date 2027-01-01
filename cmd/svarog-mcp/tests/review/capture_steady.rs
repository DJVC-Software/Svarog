//! L'image de la carte « Stabilisation » (SV-522) : plan1 choisi, la
//! case cochée depuis l'inspecteur, la force tapée ; le vrai serveur
//! lance l'analyse par vidstabdetect, et la carte la montre en cours puis
//! prête. Ce que `just capture` écrit dans
//! `target/captures/stabilisation-en-cours.png`, `stabilisation.png` et
//! `stabilisation-1280.png`.
//!
//! Sur un ffmpeg sans libvidstab, la carte dit pourquoi l'analyse ne se
//! fait pas : l'image le montre au lieu de l'analyse prête.

use std::error::Error as StdError;
use std::path::Path;

use egui::{Id, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::capture_added::typed;
use super::capture_transform::{choose_clip, shots};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

const RUNNING: &str = "../../target/captures/stabilisation-en-cours.png";
const LARGE: &str = "../../target/captures/stabilisation.png";
const SMALL: &str = "../../target/captures/stabilisation-1280.png";

/// Les cartes repliées pour que celle de la stabilisation se voie sans
/// défiler : le repli tient au titre.
const FOLDED: [&str; 10] = [
    "Clip",
    "Audio",
    "Transformation",
    "Couleur",
    "Effets",
    "Incrustation",
    "Masque",
    "Mouvement",
    "Effets audio",
    "Temps",
];

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_stabilization_card_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-stabilisation")?;
    if !montage::write(&site, "capture-stabilisation")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.harness.ctx.data_mut(|memory| {
        for title in FOLDED {
            memory.insert_temp(Id::new(("inspecteur-section", title)), false);
        }
    });
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Stabiliser le clip"))?;
    shown.harness.get_by_label("Stabiliser le clip").click();
    shown.harness.step();
    answered(&mut shown)?;
    typed(&mut shown, "Force", "8")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    patiently(&mut shown, |shown| {
        says(shown, &["Analyse ·", "Analyse prête", "libvidstab"])
    })?;
    painter.paint(&shown.harness).save(&root.join(RUNNING))?;
    patiently(&mut shown, |shown| {
        says(shown, &["Analyse prête", "libvidstab", "Échec"])
    })?;
    shown.harness.run_steps(4);
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    unrolled(&mut shown);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Vrai si un libellé contient l'un de `texts`.
fn says(shown: &Shown, texts: &[&str]) -> bool {
    let said = |text: &&str| shown.harness.query_by_label_contains(text).is_some();
    texts.iter().any(said)
}

/// L'inspecteur défilé jusqu'à la carte, qu'un écran de 720 points ne
/// montre pas entière sous les autres.
fn unrolled(shown: &mut Shown) {
    if let Some(head) = shown.harness.query_by_label("Stabilisation") {
        head.hover();
    }
    shown.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    shown.harness.run_steps(8);
}
