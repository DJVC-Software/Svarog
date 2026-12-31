//! Le mélange d'une piste dans sa colonne (SV-413) : son volume, remis à
//! 100 % d'un double-clic et montré en dB, Échap qui annule un glissé, et
//! son solo, chacun un seul `set_track`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) ; la voix (piste
//! 5) y est mise à 70 %.

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, press, quiet, release};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;

/// [`accepts`], la voix à 70 %.
fn quieter(method: &str, params: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    if let Some(tracks) = page["tracks"].as_array_mut() {
        for track in tracks.iter_mut().filter(|track| track["name"] == "Voix") {
            track["volume"] = json!(70);
        }
    }
    outcome(&page, false)
}

/// La fenêtre, la voix à 70 % montrée.
fn shown() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::new(Mode::Serve, quieter)?;
    shown.until_shown("voix.wav")?;
    Ok(shown)
}

/// Le centre du réglage `label` de la rangée de Voix.
fn under_voice(shown: &Shown, label: &str) -> Result<egui::Pos2, String> {
    let row = shown
        .harness
        .get_by_label("Voix")
        .parent()
        .map(|row| row.accesskit_node().id());
    let node = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or(format!("pas de « {label} » sous Voix"))?;
    Ok(node.rect().center())
}

/// Le volume se lit en pour cent et en décibels.
///
/// La mutation qu'elle tue, dans `window/rack/volume.rs` : le gain en dB
/// tu, ou compté en amplitude plutôt qu'en puissance.
#[test]
fn the_track_volume_reads_in_percent_and_decibels() -> TestResult {
    let shown = shown()?;
    let row = shown
        .harness
        .get_by_label("Voix")
        .parent()
        .map(|row| row.accesskit_node().id());
    let level = shown
        .harness
        .query_all_by_label("Volume")
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or("pas de volume sous Voix")?;
    assert_eq!(level.accesskit_node().role(), Role::Slider);
    assert_eq!(level.value().as_deref(), Some("70 % · −3,1 dB"));
    Ok(())
}

/// Un double-clic sur le volume le remet à 100 %, d'un seul `set_track`.
///
/// La mutation qu'elle tue, dans `window/rack/fader.rs` : le double-clic
/// lu comme deux clics, ou la valeur neutre oubliée.
#[test]
fn a_double_click_puts_the_volume_back_to_100() -> TestResult {
    let mut shown = shown()?;
    let at = under_voice(&shown, "Volume")?;
    for _ in 0..2 {
        press(&mut shown, at, &[]);
        release(&mut shown, at);
    }
    shown.until_answered()?;
    let expected = json!({ "op": "set_track", "track_id": "5", "volume": 100 });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Échap pendant un glissé l'annule : le relâchement n'écrit rien.
///
/// La mutation qu'elle tue, dans `window/rack/fader.rs` : Échap ignoré.
#[test]
fn escape_cancels_a_dragged_volume() -> TestResult {
    let mut shown = shown()?;
    let from = under_voice(&shown, "Volume")?;
    press(&mut shown, from, &[-10.0, -20.0]);
    shown.harness.key_press(Key::Escape);
    shown.harness.step();
    release(&mut shown, from + egui::vec2(-20.0, 0.0));
    assert_eq!(edits(&shown), Vec::<Value>::new());
    assert!(quiet(&shown), "un appel parti");
    Ok(())
}

/// Un clic sur le S de la voix la met en solo, d'un seul `set_track`.
///
/// La mutation qu'elle tue, dans `window/rack.rs` : le solo envoyé comme
/// le muet, ou sur une autre piste.
#[test]
fn the_s_button_puts_a_track_in_solo() -> TestResult {
    let mut shown = shown()?;
    let at = under_voice(&shown, "Solo")?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    shown.until_answered()?;
    let expected = json!({ "op": "set_track", "track_id": "5", "solo": true });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}
