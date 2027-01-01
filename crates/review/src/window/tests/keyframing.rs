//! Les images clés d'un clip dans l'inspecteur et sur le moniteur
//! (SV-422) : le losange pose ou retire l'image clé de la tête de lecture
//! en un seul `set_clip`, les flèches mènent la tête sans rien écrire, et
//! un réglage ou une poignée d'un membre animé écrit l'image clé de
//! l'instant.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan1
//! (clip 6) sur [0, 3 s), sous la tête de lecture à 0. Animé, son opacité
//! monte de 0 à 100 % et sa position X de 0 à 100 px entre 0 et 2 s.

use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::mouse::{accepts, edits, on, press, quiet, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;

/// Une rampe de `to` entre 0 et 2 s, telle que `timeline_inspect` l'écrit.
fn ramp(to: i64) -> Value {
    json!({ "keys": [
        { "at": "0/1", "at_display": "00:00:00.000", "value": 0, "ease": "linear" },
        { "at": "2/1", "at_display": "00:00:02.000", "value": to, "ease": "ease" },
    ] })
}

/// [`accepts`], le clip 6 animé dans la page que `timeline_inspect` rend.
fn animated(method: &str, params: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    if let Some(clips) = page["clips"].as_array_mut() {
        for clip in clips.iter_mut().filter(|clip| clip["id"] == "6") {
            clip["transform"] = json!({ "x": ramp(100), "opacity": ramp(100) });
        }
    }
    outcome(&page, false)
}

/// La fenêtre large servie par `script`, plan1 choisi d'un clic.
fn chosen(script: fn(&str, &Value) -> Reply) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(script)?;
    shown.until_shown("V1")?;
    let clip = on(&shown, "V1", 60.0)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    for _ in 0..50 {
        shown.harness.step();
        if quiet(&shown) {
            return Ok(shown);
        }
    }
    Err("la fenêtre ne se tait jamais".into())
}

/// Le `set_clip` du clip 6 : la transformation neutre, changée par
/// `members`.
fn set_clip(members: &[(&str, Value)]) -> Value {
    let mut transform = json!({
        "x": 0, "y": 0, "scale": 100, "rotation": 0, "opacity": 100,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0,
        "blend": "normal"
    });
    for (member, value) in members {
        transform[*member] = value.clone();
    }
    json!({ "op": "set_clip", "clip_id": "6", "transform": transform })
}

/// Les images clés `keys` d'un membre, telles que la fenêtre les écrit.
fn keys(keys: &[(&str, i64, &str)]) -> Value {
    let written: Vec<Value> = keys
        .iter()
        .map(|(at, value, ease)| json!({ "at": at, "value": value, "ease": ease }))
        .collect();
    json!({ "keys": written })
}

/// Le clic sur le bouton `label`, puis une image.
fn click(shown: &mut Shown, label: &str) {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
}

/// La tête de lecture de la fenêtre.
fn playhead(shown: &Shown) -> Option<Timecode> {
    Some(shown.harness.state().as_ref()?.sight.playhead)
}

/// Le losange d'une opacité fixe l'anime d'une image clé à la tête de
/// lecture, à sa valeur, en un seul `set_clip`.
///
/// La mutation qu'elle tue, dans `window/inspector/transform.rs` : le
/// losange rangé sous un autre membre, ou posé ailleurs qu'à la tête.
#[test]
fn the_diamond_of_a_fixed_member_animates_it_at_the_playhead() -> TestResult {
    let mut shown = chosen(accepts)?;
    click(&mut shown, "Image clé : Opacité");
    shown.until_answered()?;
    let opacity = keys(&[("0/1", 100, "linear")]);
    assert_eq!(edits(&shown), [set_clip(&[("opacity", opacity)])]);
    Ok(())
}

/// Le losange sur une image clé la retire, et garde les autres membres
/// tels quels.
#[test]
fn the_diamond_on_a_key_removes_it() -> TestResult {
    let mut shown = chosen(animated)?;
    click(&mut shown, "Image clé : Opacité");
    shown.until_answered()?;
    let ramp = keys(&[("0/1", 0, "linear"), ("2/1", 100, "ease")]);
    let expected = set_clip(&[("x", ramp), ("opacity", keys(&[("2/1", 100, "ease")]))]);
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// La flèche de droite mène la tête à l'image clé suivante, celle de
/// gauche la ramène, sans rien écrire.
#[test]
fn the_arrows_lead_the_playhead_to_the_neighbouring_keys() -> TestResult {
    let mut shown = chosen(animated)?;
    click(&mut shown, "Image clé suivante : Opacité");
    assert_eq!(playhead(&shown), Some(Timecode::new(2, 1)?));
    click(&mut shown, "Image clé précédente : Opacité");
    assert_eq!(playhead(&shown), Some(Timecode::ZERO));
    assert!(edits(&shown).is_empty(), "une flèche n'écrit rien");
    Ok(())
}

/// Glisser une opacité animée change l'image clé de la tête de lecture,
/// pas la valeur entière.
#[test]
fn dragging_an_animated_member_writes_the_key_of_the_playhead() -> TestResult {
    let mut shown = chosen(animated)?;
    let from = dial(&shown, "Opacité")?;
    press(&mut shown, from, &[10.0, 30.0]);
    release(&mut shown, from + vec2(30.0, 0.0));
    shown.until_answered()?;
    let expected = set_clip(&[
        ("x", keys(&[("0/1", 0, "linear"), ("2/1", 100, "ease")])),
        (
            "opacity",
            keys(&[("0/1", 30, "linear"), ("2/1", 100, "ease")]),
        ),
    ]);
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le cadre du moniteur glissé sur un clip à la position animée écrit
/// l'image clé de la tête de lecture ; la position Y, fixe, prend sa
/// nouvelle valeur.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "un glissé de quelques centaines de pixels, arrondi"
)]
fn the_monitor_frame_writes_the_key_of_an_animated_position() -> TestResult {
    let mut shown = chosen(animated)?;
    let body = shown.harness.get_by_label("Cadre du clip").rect();
    let zoom = body.width() / 1920.0;
    let moved = vec2(40.0, -20.0);
    drag(&mut shown, body.center(), body.center() + moved);
    shown.until_answered()?;
    let pixels = |points: f32| i64::from((points / zoom).round() as i32);
    let expected = set_clip(&[
        (
            "x",
            keys(&[("0/1", pixels(moved.x), "linear"), ("2/1", 100, "ease")]),
        ),
        ("y", json!(pixels(moved.y))),
        (
            "opacity",
            keys(&[("0/1", 0, "linear"), ("2/1", 100, "ease")]),
        ),
    ]);
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le centre du réglage `label`.
fn dial(shown: &Shown, label: &str) -> Result<Pos2, Box<dyn std::error::Error>> {
    let node = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or(format!("pas de réglage {label}"))?;
    Ok(node.rect().center())
}

/// Un glissé de `from` à `to` en deux images.
fn drag(shown: &mut Shown, from: Pos2, to: Pos2) {
    let harness = &mut shown.harness;
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    harness.hover_at(from + (to - from) / 2.0);
    harness.step();
    harness.hover_at(to);
    harness.step();
    harness.drop_at(to);
    harness.step();
}
