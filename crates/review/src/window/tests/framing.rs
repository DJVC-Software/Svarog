//! La transformation et la couleur de l'image d'un clip dans l'inspecteur
//! (SV-396, SV-397) : chaque réglage glissé, un seul `set_clip` au
//! relâchement, et les sections absentes d'un clip qui n'a pas d'image.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, l'image neutre ; sur Voix, la voix
//! (clip 9) sur [40, 440).

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};

/// La fenêtre large, le clip sous `x` pixels de la piste `lane` choisi
/// d'un clic.
pub(super) fn chosen(lane: &str, x: f32) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    let clip = on(&shown, lane, x)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    shown.harness.step();
    Ok(shown)
}

/// Glisser l'échelle de 25 points vers la droite la porte à 125 %, en un
/// seul `set_clip` au relâchement, la transformation entière.
///
/// La mutation qu'elle tue, dans `window/inspector/transform.rs` : le
/// réglage envoyé à chaque image, jamais envoyé, ou rangé sous un autre
/// membre.
#[test]
fn dragging_the_scale_sends_one_whole_transform_on_release() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    let from = dial(&mut shown, "Échelle")?;
    press(&mut shown, from, &[10.0, 25.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(25.0, 0.0));
    shown.until_answered()?;
    let transform = json!({
        "x": 0, "y": 0, "scale": 125, "rotation": 0, "opacity": 100,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0,
        "blend": "normal"
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "transform": transform });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Glisser la saturation de 30 points vers la gauche la porte à 70 %, en
/// un seul `set_clip` au relâchement, la correction entière.
///
/// La mutation qu'elle tue, dans `window/inspector/color.rs` : la
/// couleur rangée sous un autre membre, ou envoyée comme transformation.
#[test]
fn dragging_the_saturation_sends_one_whole_color_on_release() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    let from = dial(&mut shown, "Saturation")?;
    press(&mut shown, from, &[-10.0, -30.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(-30.0, 0.0));
    shown.until_answered()?;
    let color = json!({
        "brightness": 0, "contrast": 100, "saturation": 70, "gamma": 100,
        "temperature": 6500
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "color": color });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le centre du réglage `label`, amené dans la vue : l'inspecteur défile
/// quand ses cartes passent la hauteur de la fenêtre.
pub(super) fn dial(
    shown: &mut Shown,
    label: &str,
) -> Result<egui::Pos2, Box<dyn std::error::Error>> {
    let slider = |shown: &Shown| {
        shown
            .harness
            .query_all_by_label(label)
            .find(|node| node.accesskit_node().role() == Role::Slider)
            .map(|node| (node.rect().center(), node.accesskit_node().id()))
    };
    let (_, id) = slider(shown).ok_or(format!("pas de réglage {label}"))?;
    shown.harness.get_by(|node| node.id() == id).scroll_to_me();
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
    Ok(slider(shown).ok_or(format!("pas de réglage {label}"))?.0)
}

/// Une voix n'a pas d'image : son inspecteur n'a pas de section
/// « Transformation » ni « Couleur ».
#[test]
fn a_clip_of_an_audio_track_has_no_picture_sections() -> TestResult {
    let shown = chosen("Voix", 200.0)?;
    let count = |label| shown.harness.query_all_by_label(label).count();
    assert!(count("Volume du clip") > 0, "l'inspecteur de la voix");
    for label in ["Transformation", "Échelle", "Couleur", "Saturation"] {
        assert_eq!(count(label), 0, "{label}");
    }
    Ok(())
}

/// LE CRITÈRE (SV-466, défaut 10) : la vitesse de la carte Clip et
/// l'échelle de la carte Transformation commencent au même x, et le
/// libellé le plus long de l'une ne passe pas sur les valeurs de l'autre.
///
/// La mutation qu'elle tue, dans `window/inspector/column.rs` : chaque
/// grille à la largeur de ses propres libellés.
#[test]
fn two_cards_start_their_values_at_the_same_x() -> TestResult {
    let shown = chosen("V1", 180.0)?;
    let left = |shown: &Shown, label: &str| {
        shown
            .harness
            .query_all_by_label(label)
            .find(|node| node.accesskit_node().role() == Role::Slider)
            .map(|node| node.rect().left())
    };
    let (speed, scale) = (left(&shown, "Vitesse · curseur"), left(&shown, "Échelle"));
    assert_eq!(speed, scale);
    let widest = shown
        .harness
        .query_all_by_label("Recadrage gauche")
        .find(|node| node.accesskit_node().role() == Role::Label)
        .map(|node| node.rect().right())
        .ok_or("pas de libellé « Recadrage gauche »")?;
    assert!(
        speed.is_some_and(|x| x > widest),
        "{speed:?} contre {widest}"
    );
    Ok(())
}
