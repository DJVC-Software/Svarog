//! Décaler la sélection d'une trame, et copier puis coller les réglages
//! d'un clip (SV-466, `window/grip/keyed.rs`, `domain/edit/nudge.rs`,
//! `domain/edit/looks.rs`) : chacun un seul appel ; et la bulle d'un
//! glissé (`window/timeline/bubble.rs`).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : sur V1 (piste
//! 4), plan1 (clip 6) sur [0, 120) pixels, plan2 (clip 7) sur [120, 240),
//! plan3 (clip 8) sur [240, 360), à 24 i/s.

use egui::{Key, Modifiers};
use serde_json::{Value, json};

use super::TestResult;
use super::mouse::{accepts, edits, on, press, quiet, release};
use super::selection::{click, key, shown};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;

/// LE CRITÈRE : plan2 choisi, Alt+Droite le pousse d'une trame, d'un
/// seul `move` sur sa piste.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : Alt+Droite lu
/// comme Droite, qui mène la tête de lecture sans rien écrire.
#[test]
fn alt_right_nudges_the_chosen_clip_one_frame_later() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::ALT, Key::ArrowRight)?;
    let moved = json!({ "op": "move", "clip_id": "7", "track_id": "4", "at": "73/24" });
    assert_eq!(edits(&shown), [moved]);
    Ok(())
}

/// Alt+Gauche le ramène d'une trame.
///
/// La mutation qu'elle tue : les deux sens échangés.
#[test]
fn alt_left_nudges_the_chosen_clip_one_frame_earlier() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::ALT, Key::ArrowLeft)?;
    let moved = json!({ "op": "move", "clip_id": "7", "track_id": "4", "at": "71/24" });
    assert_eq!(edits(&shown), [moved]);
    Ok(())
}

/// Le projet de test, plan1 désaturé.
fn graded(method: &str, params: &Value) -> Reply {
    if params["name"].as_str() != Some("timeline_inspect") {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    let Some(clips) = page["clips"].as_array_mut() else {
        return Reply::Error;
    };
    for clip in clips.iter_mut().filter(|clip| clip["id"] == "6") {
        clip["color"] = json!({ "saturation": 0 });
    }
    outcome(&page, false)
}

/// LE CRITÈRE : plan1 désaturé copié, plan3 choisi, Ctrl+Alt+V lui pose
/// la même couleur, d'un seul `set_clip`, et ne colle aucun clip.
///
/// La mutation qu'elle tue : Ctrl+Alt+V lu comme Ctrl+V, qui collerait
/// plan1 à la tête de lecture.
#[test]
fn ctrl_alt_v_pastes_the_copied_looks_on_the_chosen_clip() -> TestResult {
    let mut shown = shown(graded)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::C)?;
    click(&mut shown, "plan3.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND | Modifiers::ALT, Key::V)?;
    let sent = edits(&shown);
    let [only] = sent.as_slice() else {
        return Err(format!("{sent:?}").into());
    };
    assert_eq!(only["op"], "set_clip");
    assert_eq!(only["clip_id"], "8");
    assert_eq!(only["color"]["saturation"], 0);
    Ok(())
}

/// Sans rien de copié, Ctrl+Alt+V n'écrit rien.
#[test]
fn ctrl_alt_v_without_a_copy_writes_nothing() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan3.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND | Modifiers::ALT, Key::V)?;
    assert!(edits(&shown).is_empty());
    assert!(quiet(&shown));
    Ok(())
}

/// LE CRITÈRE de la bulle : plan2, pris en son milieu et glissé de 40
/// pixels, dit qu'il commencerait en 4 s, une seconde plus tard ; le
/// relâchement la fait partir.
///
/// La mutation qu'elle tue, dans `window/timeline/bubble.rs` : la bulle
/// jamais montrée pendant un glissé, ou restée après.
#[test]
fn a_dragged_clip_shows_where_it_would_start() -> TestResult {
    let mut shown = shown(accepts)?;
    let from = on(&shown, "V1", 180.0)?;
    press(&mut shown, from, &[10.0, 40.0]);
    let bubble = "00:00:04.000 (+00:00:01.000)";
    assert!(shown.shows(bubble), "bulle absente");
    release(&mut shown, from + egui::vec2(40.0, 0.0));
    shown.until_answered()?;
    assert!(!shown.shows(bubble), "bulle restée");
    Ok(())
}
