//! La carte « Mouvement » de l'inspecteur (SV-431) : un punch ajouté à la
//! tête de lecture, en un seul `set_clip` qui porte les mouvements
//! entiers ; aucune carte pour un clip sans image.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7), immobile ; la tête de lecture au début.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};

/// La fenêtre large, le clip sous `x` pixels de la piste `lane` choisi
/// d'un clic, la carte amenée dans la vue.
fn chosen(lane: &str, x: f32) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    let clip = on(&shown, lane, x)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    shown.harness.step();
    if let Some(card) = shown.harness.query_all_by_label("Mouvement").last() {
        card.scroll_to_me();
    }
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
    Ok(shown)
}

/// La mutation qu'elle tue, dans `window/inspector/motion.rs` et
/// `client/write/request/setting.rs` : le punch posé ailleurs qu'à la tête,
/// à une autre force, ou les autres membres tus — un serveur les
/// garderait alors au lieu de les vider.
#[test]
fn adding_a_punch_sends_the_whole_motion_once() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "+ Punch")
        .click();
    shown.harness.step();
    shown.until_answered()?;
    let motion = json!({
        "punch": [{ "at": "0/1", "strength": 14 }],
        "shake": [],
        "pulse": { "at": [] },
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "motion": motion });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Une voix n'a pas d'image, donc pas de caméra.
#[test]
fn a_clip_of_an_audio_track_has_no_motion_card() -> TestResult {
    let shown = chosen("Voix", 200.0)?;
    assert!(shown.harness.query_all_by_label("Volume du clip").count() > 0);
    assert_eq!(shown.harness.query_all_by_label("Mouvement").count(), 0);
    Ok(())
}
