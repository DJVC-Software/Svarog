//! Les curseurs avec unité de l'inspecteur (SV-482, `inspector/gauge.rs`) :
//! chacun se glisse sans rien écrire, part en un seul `set_clip` au
//! relâchement, revient à sa valeur par défaut d'un double-clic, et se
//! tape à côté dans sa forme exacte.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, 3 s à 24 i/s, à 100 % sans fondu.

use egui::vec2;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::framing::{chosen, dial};
use super::mouse::{accepts, edits, press, release};
use super::titles::retype;
use super::{Shown, TestResult};

/// Un glissé de `by` points sur le curseur `label`, puis la réponse ; ce
/// qui est parti pendant le glissé, puis à la fin.
fn slid(
    shown: &mut Shown,
    label: &str,
    by: f32,
) -> Result<(Vec<Value>, Vec<Value>), Box<dyn std::error::Error>> {
    let from = dial(shown, label)?;
    press(shown, from, &[by / 2.0, by]);
    let during = edits(shown);
    release(shown, from + vec2(by, 0.0));
    shown.until_answered()?;
    Ok((during, edits(shown)))
}

/// LE CRITÈRE : glisser la vitesse de 50 points vers la gauche la porte à
/// 50 %, d'un seul `set_clip` au relâchement, en fraction exacte.
///
/// La mutation qu'elle tue, dans `inspector/clip/speed.rs` : une écriture
/// à chaque image du glissé, ou le pour cent envoyé comme vitesse.
#[test]
fn dragging_the_speed_sends_one_exact_speed_on_release() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    let (during, after) = slid(&mut shown, "Vitesse · curseur", -50.0)?;
    assert!(during.is_empty(), "écrit pendant le glissé");
    let expected = json!({ "op": "set_clip", "clip_id": "7", "speed": "1/2" });
    assert_eq!(after, [expected]);
    Ok(())
}

/// LE CRITÈRE : la vitesse tapée `1/3` part en tiers exact, que le curseur
/// en pour cent ne saurait dire.
///
/// La mutation qu'elle tue, dans `inspector/gauge.rs` : le champ lu par
/// le curseur, arrondi à 33 %.
#[test]
fn a_typed_speed_keeps_its_rational_precision() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    retype(&mut shown, "Vitesse", "1/3")?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "speed": "1/3" });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// LE CRITÈRE : glisser le fondu de sortie de 24 points, à une demi-image
/// par point, le porte à 12 images, une demi-seconde, à l'image près.
///
/// La mutation qu'elle tue, dans `inspector/clip/sound.rs` : le fondu
/// rangé sous l'entrée, ou compté en secondes au lieu d'images.
#[test]
fn dragging_a_fade_sends_whole_frames() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    let (during, after) = slid(&mut shown, "Fondu de sortie (s) · curseur", 24.0)?;
    assert!(during.is_empty(), "écrit pendant le glissé");
    let expected = json!({ "op": "set_clip", "clip_id": "7", "fade_out": "1/2" });
    assert_eq!(after, [expected]);
    Ok(())
}

/// LE CRITÈRE : un double-clic sur la vitesse d'un clip à 200 % la rend à
/// 100 %, d'un seul `set_clip`.
///
/// La mutation qu'elle tue, dans `inspector/gauge.rs` : le double-clic
/// jamais lu, ou la valeur par défaut d'un autre curseur.
#[test]
fn a_double_click_sets_the_speed_back_to_its_default() -> TestResult {
    use crate::client::tests::stub::Reply;
    use crate::client::tests::writing::served;
    fn doubled(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| page["clips"][1]["speed"] = json!("2/1")),
            _ => accepts(method, params),
        }
    }
    let mut shown = Shown::wide(doubled)?;
    shown.until_shown("V1")?;
    let plan2 = super::mouse::on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.step();
    // Le clic qui a choisi plan2, trop proche, ferait des deux suivants
    // un deuxième et un troisième clic : le temps passe d'abord.
    shown.harness.run_steps(100);
    let at = dial(&mut shown, "Vitesse · curseur")?;
    for _ in 0..2 {
        press(&mut shown, at, &[]);
        release(&mut shown, at);
    }
    shown.until_answered()?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "speed": "1/1" });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// LE CRITÈRE : le volume tapé en décibels, −6 dB, part à 50 %.
///
/// La mutation qu'elle tue, dans `rack/volume.rs` : les décibels lus en
/// pour cent.
#[test]
fn a_volume_typed_in_decibels_sends_its_percent() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    retype(&mut shown, "Volume (dB)", "-6")?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "volume": 50 });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// LE CRITÈRE : l'opacité tapée, 80 %, part dans la transformation
/// entière, d'un seul `set_clip`.
///
/// La mutation qu'elle tue, dans `inspector/dial/typed.rs` : le champ
/// jamais validé, ou rangé sous un autre membre.
#[test]
fn an_opacity_typed_sends_the_whole_transform() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    dial(&mut shown, "Opacité")?;
    retype(&mut shown, "Opacité · saisie", "80")?;
    let transform = json!({
        "x": 0, "y": 0, "scale": 100, "rotation": 0, "opacity": 80,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0,
        "blend": "normal"
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "transform": transform });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// LE CRITÈRE : la transition de 3 s, une demi-seconde, glissée de 16
/// points à un quart de paire d'images par point, s'allonge de quatre
/// paires, à 20 images : 5/6 s, d'un seul `set_transition` qui garde sa
/// forme, toujours un nombre pair d'images.
///
/// La mutation qu'elle tue, dans `inspector/shape.rs` : le curseur compté
/// en images seules, qui proposerait une durée impaire.
#[test]
fn dragging_a_transition_duration_keeps_an_even_count_of_frames() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    shown
        .harness
        .get_by_label("Coupe de V1 à 00:00:03.000")
        .click();
    shown.harness.run_steps(2);
    let (during, after) = slid(&mut shown, "Durée (s) · curseur", 16.0)?;
    assert!(during.is_empty(), "écrit pendant le glissé");
    let longer = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                         "kind": "cross_fade", "duration": "5/6" });
    assert_eq!(after, [longer]);
    Ok(())
}
