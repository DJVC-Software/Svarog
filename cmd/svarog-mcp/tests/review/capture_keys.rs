//! L'image d'un clip animé par ses images clés (SV-422) : plan1 choisi,
//! son opacité et sa position X animées depuis la carte Transformation —
//! le losange à 0, un réglage glissé à 2 s —, chaque geste écrit par le
//! serveur de la fenêtre et relu ; puis la tête de lecture menée au milieu
//! de l'animation, les cartes Clip et Audio repliées, où le moniteur montre l'image que le serveur rend. Ce
//! que `just capture` écrit dans `target/captures/images-cles.png`
//! (losanges creux, à mi-animation) et `images-cles-sur-cle.png`
//! (losanges pleins, sur la dernière image clé, en 1280 × 720).

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Phase, SystemFont};
use svarog_timeline::Timecode;

use super::capture_transform::{choose_clip, drag, shots, value};
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_keyframes_mid_animation_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    captured("images-cles", [1600.0, 1000.0], 1)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_keyframes_on_a_key_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    captured("images-cles-sur-cle", [1280.0, 720.0], 2)
}

/// plan1 animé, la tête menée à `seconds`, puis l'image de la fenêtre de
/// `frame` points écrite dans `target/captures/{name}.png`.
fn captured(name: &str, frame: [f32; 2], seconds: i64) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(&format!("capture-{name}"))?;
    if !montage::write(&site, &format!("capture-{name}"))? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(frame[0], frame[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shots(shown) > 0)?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows("Transformation"))?;
    // Les cartes Clip et Audio repliées : la carte Transformation tient
    // alors sous l'en-tête, même en 1280 × 720.
    for title in ["Clip", "Audio"] {
        let head = shown.harness.get_by_role_and_label(Role::Button, title);
        head.click();
        shown.harness.run_steps(2);
    }
    animate(&mut shown)?;
    lead(&mut shown, seconds - 2)?;
    let wanted = Timecode::new(seconds, 1)?;
    patiently(&mut shown, |shown| shot_at(shown) == Some(wanted))?;
    answered(&mut shown)?;
    for _ in 0..3 {
        shown.harness.step();
    }
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// L'opacité de 0 à 100 % et la position X de 0 à 200 px, entre 0 et
/// 2 s : un losange et un réglage glissé à 0, la tête menée à 2 s, deux
/// réglages glissés ; chaque valeur relue du serveur.
fn animate(shown: &mut Shown) -> Result<(), Box<dyn StdError>> {
    for label in ["Opacité", "Position X"] {
        answered(shown)?;
        shown
            .harness
            .get_by_label(&format!("Image clé : {label}"))
            .click();
        shown.harness.step();
    }
    drag(shown, "Opacité", -100.0)?;
    lead(shown, 2)?;
    drag(shown, "Opacité", 100.0)?;
    drag(shown, "Position X", 100.0)?;
    let read = [value(shown, "Opacité")?, value(shown, "Position X")?];
    assert!(
        (read[0] - 100.0).abs() < 0.5 && (read[1] - 200.0).abs() < 0.5,
        "{read:?}"
    );
    Ok(())
}

/// La tête de lecture menée de `seconds` secondes, une Maj+flèche par
/// seconde.
pub(super) fn lead(shown: &mut Shown, seconds: i64) -> Result<(), Box<dyn StdError>> {
    answered(shown)?;
    let key = if seconds < 0 {
        Key::ArrowLeft
    } else {
        Key::ArrowRight
    };
    for _ in 0..seconds.abs() {
        shown.harness.key_press_modifiers(Modifiers::SHIFT, key);
        shown.harness.step();
    }
    Ok(())
}

/// L'instant de la dernière image que le moniteur a reçue : celle de
/// l'instant d'avant peut arriver après que la tête a bougé.
pub(super) fn shot_at(shown: &Shown) -> Option<Timecode> {
    let window = shown.harness.state().as_ref()?;
    let Phase::Attached(desk) = window.review().phase() else {
        return None;
    };
    desk.monitor().shot().map(|(shot, _)| shot.at)
}
