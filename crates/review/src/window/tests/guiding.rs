//! La piste guide dans la fenêtre (SV-485) : le casque de sa colonne,
//! un seul `set_track`, et la ligne « `TikTok` » de l'inspecteur d'un clip
//! guide.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) ; sous
//! [`guided`], la voix (piste 5) y est guide, et son clip, posé à 1 s, lit
//! sa source depuis 13,4 s.

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, release};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;
use crate::window::rack::GUIDE;

/// [`accepts`], la voix guide.
fn guided(method: &str, params: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    if let Some(tracks) = page["tracks"].as_array_mut() {
        for track in tracks.iter_mut().filter(|track| track["name"] == "Voix") {
            track["guide"] = json!(true);
        }
    }
    if let Some(clips) = page["clips"].as_array_mut() {
        for clip in clips.iter_mut().filter(|clip| clip["track_id"] == "5") {
            clip["source"]["start"] = json!("67/5");
        }
    }
    outcome(&page, false)
}

/// La bascule guide de la rangée de Voix.
fn toggle(shown: &Shown) -> Result<egui::Pos2, String> {
    let row = shown
        .harness
        .get_by_label("Voix")
        .parent()
        .map(|row| row.accesskit_node().id());
    let node = shown
        .harness
        .query_all_by_label(GUIDE)
        .find(|node| node.parent().map(|row| row.accesskit_node().id()) == row)
        .ok_or("pas de bascule guide sous Voix")?;
    Ok(node.rect().center())
}

/// Un clic sur le casque de la voix en fait une piste guide, d'un seul
/// `set_track`.
///
/// La mutation qu'elle tue, dans `window/rack/guide.rs` : la bascule
/// envoyée comme le solo, ou sans la nier.
#[test]
fn the_headphones_make_a_track_a_guide() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let at = toggle(&shown)?;
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    shown.until_answered()?;
    let expected = json!({ "op": "set_track", "track_id": "5", "guide": true });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le clip guide choisi dit dans l'inspecteur le passage à choisir dans
/// l'application : sa source lue depuis 13,4 s, posé à 1 s, le son doit y
/// commencer à 12,4 s.
///
/// La mutation qu'elle tue, dans `window/inspector/clip.rs` : la place du
/// clip oubliée (« dès 0:13.4 »), ou la ligne montrée hors guide.
#[test]
fn a_guide_clip_says_which_passage_to_pick_in_the_app() -> TestResult {
    let mut shown = Shown::wide(guided)?;
    shown.until_shown("V1")?;
    let voice = on(&shown, "Voix", 180.0)?;
    press(&mut shown, voice, &[]);
    release(&mut shown, voice);
    shown.harness.step();
    assert!(shown.harness.query_by_label("dès 0:12.4").is_some());
    Ok(())
}
