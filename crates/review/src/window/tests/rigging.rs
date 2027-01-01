//! Le cadre du clip choisi sur le moniteur (SV-402) : glisser
//! l'intérieur, un coin ou la poignée de rotation envoie un seul
//! `set_clip` au relâchement, la transformation entière ; Échap n'envoie
//! rien ; un clip hors de la tête de lecture n'a pas de cadre.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`), 1920 × 1080 : sur
//! V1, plan1 (clip 6) sur [0, 120) pixels de la timeline, sous la tête de
//! lecture à 0, l'image neutre ; plan2 (clip 7) sur [120, 240).

use egui::{Key, Pos2, Rect, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, quiet, release};
use super::{Shown, TestResult};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// Le nœud de l'intérieur du cadre.
const BODY: &str = "Cadre du clip";

/// La fenêtre large, le clip sous `x` pixels de V1 choisi d'un clic.
fn chosen(x: f32) -> Result<Shown, Box<dyn std::error::Error>> {
    chosen_from(accepts, x)
}

/// [`chosen`], le bouchon répondant par `script`.
fn chosen_from(
    script: fn(&str, &Value) -> Reply,
    x: f32,
) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(script)?;
    shown.until_shown("V1")?;
    let clip = on(&shown, "V1", x)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    settle(&mut shown)?;
    Ok(shown)
}

/// Des images jusqu'à ce qu'aucune réponse n'arrive plus : la lecture de
/// l'image du clip choisi peut répondre en retard sur une machine chargée,
/// et serait prise pour une réponse au geste que l'épreuve mène ensuite.
fn settle(shown: &mut Shown) -> TestResult {
    for _ in 0..50 {
        shown.harness.step();
        if quiet(shown) {
            return Ok(());
        }
    }
    Err("la fenêtre ne se tait jamais".into())
}

/// La place du nœud `label`.
fn place(shown: &Shown, label: &str) -> Result<Rect, String> {
    let node = shown.harness.query_by_label(label);
    Ok(node.ok_or(format!("pas de « {label} »"))?.rect())
}

/// Un appui en `from`, le pointeur mené jusqu'à `to` en deux images ;
/// Échap tapé avant le relâchement si `escape`.
fn drag(shown: &mut Shown, (from, to): (Pos2, Pos2), escape: bool) {
    let harness = &mut shown.harness;
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    harness.hover_at(from + (to - from) / 2.0);
    harness.step();
    harness.hover_at(to);
    harness.step();
    if escape {
        harness.key_press(Key::Escape);
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
}

/// Le `set_clip` du clip 6 qui écrit la transformation neutre changée par
/// `members`.
fn set_clip(members: &[(&str, i64)]) -> Value {
    let mut transform = json!({
        "x": 0, "y": 0, "scale": 100, "rotation": 0, "opacity": 100,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0,
        "blend": "normal"
    });
    for (member, value) in members {
        transform[*member] = json!(value);
    }
    json!({ "op": "set_clip", "clip_id": "6", "transform": transform })
}

/// Glisser l'intérieur du cadre déplace le clip du glissé ramené aux
/// pixels du projet, en un seul `set_clip` au relâchement.
///
/// La mutation qu'elle tue, dans `window/monitor/rig.rs` : le
/// `set_clip` envoyé à chaque image, ou le déplacement compté en points de
/// l'écran plutôt qu'en pixels du projet.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "un glissé de quelques centaines de pixels, arrondi"
)]
fn dragging_the_frame_moves_the_clip_with_one_set_clip() -> TestResult {
    let mut shown = chosen(60.0)?;
    let body = place(&shown, BODY)?;
    let moved = vec2(60.0, -30.0);
    let zoom = body.width() / 1920.0;
    drag(&mut shown, (body.center(), body.center() + moved), false);
    shown.until_answered()?;
    let pixels = |points: f32| i64::from((points / zoom).round() as i32);
    let expected = set_clip(&[("x", pixels(moved.x)), ("y", pixels(moved.y))]);
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Un coin mené une fois et demie plus loin du centre porte l'échelle à
/// 150 %.
///
/// La mutation qu'elle tue, dans `window/monitor/pull.rs` : l'échelle
/// prise de l'écart au point pris plutôt que de l'éloignement du centre.
#[test]
fn a_corner_pulled_away_from_the_centre_scales_the_clip() -> TestResult {
    let mut shown = chosen(60.0)?;
    let center = place(&shown, BODY)?.center();
    let corner = place(&shown, "Coin bas droit")?.center();
    drag(
        &mut shown,
        (corner, center + (corner - center) * 1.5),
        false,
    );
    shown.until_answered()?;
    assert_eq!(edits(&shown), [set_clip(&[("scale", 150)])]);
    Ok(())
}

/// La poignée de rotation menée du dessus à la droite du centre tourne
/// le clip d'un quart de tour, dans le sens horaire.
///
/// La mutation qu'elle tue : l'angle compté dans le sens trigonométrique.
#[test]
fn the_rotation_knob_led_to_the_right_turns_the_clip_a_quarter() -> TestResult {
    let mut shown = chosen(60.0)?;
    let center = place(&shown, BODY)?.center();
    let knob = place(&shown, "Rotation du clip")?.center();
    let right = center + vec2(knob.distance(center), 0.0);
    drag(&mut shown, (knob, right), false);
    shown.until_answered()?;
    assert_eq!(edits(&shown), [set_clip(&[("rotation", 90)])]);
    Ok(())
}

/// Échap pendant le glissé l'abandonne : le relâchement n'envoie rien.
///
/// La mutation qu'elle tue : Échap jamais lu, le geste relâché quand même.
#[test]
fn escape_during_the_drag_sends_nothing() -> TestResult {
    let mut shown = chosen(60.0)?;
    let body = place(&shown, BODY)?;
    drag(
        &mut shown,
        (body.center(), body.center() + vec2(80.0, 0.0)),
        true,
    );
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// Un clip choisi hors de la tête de lecture n'a pas de cadre sur le
/// moniteur, l'image montrée n'étant pas la sienne.
///
/// La mutation qu'elle tue, dans `window/monitor.rs` : le cadre du clip
/// choisi dessiné quel que soit l'instant.
#[test]
fn a_clip_away_from_the_playhead_has_no_frame() -> TestResult {
    let mut shown = chosen(180.0)?;
    shown.until_shown("Transformation")?;
    assert!(!shown.shows(BODY));
    Ok(())
}

/// Sur une piste verrouillée, le cadre se montre sans poignées, et un
/// glissé sur lui n'envoie rien : le serveur le refuserait.
///
/// La mutation qu'elle tue, dans `window/monitor.rs` : le verrou de la
/// piste jamais lu.
#[test]
fn a_frame_on_a_locked_track_has_no_handles_and_sends_nothing() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| page["tracks"][0]["locked"] = json!(true)),
            _ => accepts(method, params),
        }
    }
    let mut shown = chosen_from(locked, 60.0)?;
    let body = place(&shown, BODY)?;
    assert!(!shown.shows("Rotation du clip"));
    drag(
        &mut shown,
        (body.center(), body.center() + vec2(80.0, 0.0)),
        false,
    );
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}
