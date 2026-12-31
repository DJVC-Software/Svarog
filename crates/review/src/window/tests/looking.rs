//! La carte « Effets » de l'inspecteur d'un clip vidéo (SV-446) : un
//! réglage glissé, un seul `set_clip { effects }` au relâchement, les
//! forces entières et la LUT nommée, et aucune carte pour une voix.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, sans effet ; sur Voix, la voix
//! (clip 9) sur [40, 440).

use serde_json::json;

use super::TestResult;
use super::framing::{chosen, dial};
use super::mouse::{edits, press, release};
use egui_kittest::kittest::Queryable;

/// Glisser le flou de 40 points vers la droite le porte à 20 %, en un
/// seul `set_clip` au relâchement.
///
/// La mutation qu'elle tue, dans `window/inspector/picture.rs` ou
/// `client/write/request/setting.rs` : le réglage envoyé à chaque image,
/// rangé sous un autre effet, ou les forces nulles tues — le serveur
/// garderait alors les anciennes.
#[test]
fn dragging_the_blur_sends_every_picture_force_on_release() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    let from = dial(&mut shown, "Flou")?;
    press(&mut shown, from, &[10.0, 40.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(40.0, 0.0));
    shown.until_answered()?;
    let effects = json!({
        "blur": 20, "sharpen": 0, "vignette": 0, "grain": 0, "monochrome": 0, "lut": null
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "effects": effects });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Une voix n'a pas d'image : pas de carte « Effets » ni de flou.
#[test]
fn a_clip_of_an_audio_track_has_no_picture_effects() -> TestResult {
    let shown = chosen("Voix", 200.0)?;
    let count = |label| shown.harness.query_all_by_label(label).count();
    assert!(count("Effets audio") > 0, "l'inspecteur de la voix");
    for label in ["Effets", "Flou", "Force de la LUT"] {
        assert_eq!(count(label), 0, "{label}");
    }
    Ok(())
}
