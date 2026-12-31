//! Les images de SV-481 : le montage de test lu en boucle de 2 à 5 s,
//! accéléré à ×4, la boucle allumée et la vitesse dite au moniteur ; puis
//! lu en arrière à ×2. Ce que `just capture` écrit dans
//! `target/captures/lecture-boucle.png` et `lecture-arriere.png`.

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du projet de test attend au plus.
const RENDERING: Duration = Duration::from_secs(180);

/// Où `just capture` dépose l'image de la boucle accélérée.
const LOOPING: &str = "../../target/captures/lecture-boucle.png";
/// Et celle de la lecture arrière.
const BACKWARD: &str = "../../target/captures/lecture-arriere.png";

/// `modifiers`+`key` pressée, puis une image.
fn key(shown: &mut Shown, modifiers: Modifiers, key: Key) {
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
}

/// Des images jusqu'à ce que le moniteur dise `speed`, et qu'une image
/// de la lecture soit montrée.
fn rolling_at(shown: &mut Shown, speed: &str) -> Result<(), Box<dyn StdError>> {
    let said = format!("Vitesse {speed}");
    shown.until_within(RENDERING, |shown| {
        let playing = shown
            .harness
            .state()
            .as_ref()
            .and_then(|window| window.playing());
        playing.is_some() && shown.harness.query_by_label(&said).is_some()
    })?;
    // Quelques images de plus : la lecture relancée a montré les siennes.
    shown.harness.run_steps(12);
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_loop_and_the_speed_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-boucle")?;
    if !montage::write(&site, "capture-boucle")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    for _ in 0..2 {
        key(&mut shown, Modifiers::SHIFT, Key::ArrowRight);
    }
    key(&mut shown, Modifiers::NONE, Key::I);
    for _ in 0..3 {
        key(&mut shown, Modifiers::SHIFT, Key::ArrowRight);
    }
    key(&mut shown, Modifiers::NONE, Key::O);
    key(&mut shown, Modifiers::COMMAND, Key::L);
    key(&mut shown, Modifiers::NONE, Key::L);
    rolling_at(&mut shown, "×1")?;
    key(&mut shown, Modifiers::NONE, Key::L);
    key(&mut shown, Modifiers::NONE, Key::L);
    rolling_at(&mut shown, "×4")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LOOPING))?;
    key(&mut shown, Modifiers::NONE, Key::J);
    key(&mut shown, Modifiers::NONE, Key::J);
    rolling_at(&mut shown, "arrière ×2")?;
    painter.paint(&shown.harness).save(&root.join(BACKWARD))
}
