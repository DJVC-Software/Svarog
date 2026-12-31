//! L'incrustation et le masque d'un clip dans la fenêtre (SV-447) : un
//! fond posé d'un bouton ou pris à la pipette sur le moniteur, un masque
//! posé d'une forme puis glissé par son centre sur le moniteur, chacun en
//! un seul `set_clip`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`), 1920 × 1080 : sur
//! V1, plan1 (clip 6) sur [0, 120) pixels, sous la tête de lecture à 0 ;
//! plan2 (clip 7) sur [120, 240).

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use egui::{Pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use image_webp::{ColorType, WebPEncoder};
use serde_json::{Value, json};

use super::framing::chosen;
use super::mouse::{accepts, edits, on, press, quiet, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;

/// Le cadre du clip sur le moniteur, celui de l'image entière.
const BODY: &str = "Cadre du clip";

/// La couleur de la moitié gauche de l'image que le bouchon rend.
const LEFT: [u8; 4] = [18, 224, 52, 255];

/// Le bouton `label` amené dans la vue, puis cliqué.
fn click(shown: &mut Shown, label: &str) -> TestResult {
    let id = shown
        .harness
        .query_by_label(label)
        .ok_or(format!("pas de « {label} »"))?
        .accesskit_node()
        .id();
    shown.harness.get_by(|node| node.id() == id).scroll_to_me();
    shown.harness.run_steps(20);
    shown.harness.get_by(|node| node.id() == id).click();
    shown.harness.run_steps(2);
    Ok(())
}

/// Le `set_clip` du clip 7 qu'un bouton de la carte envoie.
fn written(shown: &Shown) -> Vec<Value> {
    edits(shown)
}

/// « Vert » pose un fond vert pur, ses réglages par défaut, en un seul
/// `set_clip { key }`.
///
/// Tue, dans `window/inspector/keyer.rs` et `client/write/request/cutout.rs` :
/// un réglage tu, la couleur écrite d'une autre forme, ou l'incrustation
/// rangée sous les effets.
#[test]
fn the_green_button_sends_one_whole_key() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    click(&mut shown, "Vert")?;
    shown.until_answered()?;
    let key = json!({ "color": "#00ff00", "tolerance": 30, "softness": 10, "spill": 50 });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "key": key });
    assert_eq!(written(&shown), [expected]);
    Ok(())
}

/// « Ellipse » pose le masque centré, chaque mesure nommée.
///
/// Tue, dans `window/inspector/veil.rs` : la forme ignorée, ou une mesure
/// tue que le serveur garderait.
#[test]
fn choosing_the_ellipse_lays_the_centered_mask() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    click(&mut shown, "Ellipse")?;
    shown.until_answered()?;
    let mask = json!({ "shape": "ellipse", "x": 50, "y": 50, "width": 50, "height": 50,
                       "feather": 0, "invert": false });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "mask": mask });
    assert_eq!(written(&shown), [expected]);
    Ok(())
}

/// `preview` rend une image 16 × 9 dont la moitié gauche est `LEFT`, la
/// droite rouge ; le reste comme `accepts`.
fn painted(method: &str, params: &Value) -> Reply {
    if params["name"] != "preview" {
        return accepts(method, params);
    }
    let pixels: Vec<u8> = (0..16 * 9)
        .flat_map(|rank| {
            if rank % 16 < 8 {
                LEFT
            } else {
                [255, 0, 0, 255]
            }
        })
        .collect();
    let mut webp = Vec::new();
    if WebPEncoder::new(&mut webp)
        .encode(&pixels, 16, 9, ColorType::Rgba8)
        .is_err()
    {
        return Reply::Error;
    }
    let report = json!({ "media_id": null, "at": params["arguments"]["at"], "width": 16,
                         "height": 9, "format": "webp", "quality": null, "read": "source" });
    Reply::Result(json!({
        "content": [
            { "type": "text", "text": report.to_string() },
            { "type": "image", "data": STANDARD.encode(&webp), "mimeType": "image/webp" },
        ],
        "structuredContent": report,
        "isError": false,
    }))
}

/// La fenêtre large répondant par `script`, plan1 choisi sous la tête de
/// lecture, puis des images jusqu'au silence.
fn first(script: fn(&str, &Value) -> Reply) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(script)?;
    shown.until_shown("V1")?;
    let clip = on(&shown, "V1", 60.0)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    for _ in 0..50 {
        shown.harness.step();
        if quiet(&shown) && shown.harness.query_by_label(BODY).is_some() {
            return Ok(shown);
        }
    }
    Err("le moniteur ne montre pas le cadre".into())
}

/// La pipette armée, un clic sur la moitié gauche de l'image prend sa
/// couleur, au pixel près.
///
/// Tue, dans `window/monitor/pick.rs` : un canal ou une ligne de pixels
/// décalés, la pipette jamais désarmée, ou le clic pris par le cadre.
#[test]
fn the_pipette_takes_the_color_clicked_on_the_monitor() -> TestResult {
    let mut shown = first(painted)?;
    let frame = shown
        .harness
        .query_by_label(BODY)
        .ok_or("pas de cadre")?
        .rect();
    click(&mut shown, "Pipette")?;
    // Armée, la pipette prend le moniteur : le cadre ne s'y dessine plus.
    assert!(shown.harness.query_by_label(BODY).is_none());
    let at = frame.left_center() + vec2(frame.width() / 4.0, 0.0);
    press(&mut shown, at, &[]);
    release(&mut shown, at);
    shown.until_answered()?;
    let key = json!({ "color": "#12e034", "tolerance": 30, "softness": 10, "spill": 50 });
    let expected = json!({ "op": "set_clip", "clip_id": "6", "key": key });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// plan1 porte une ellipse centrée, dans la page que `timeline_inspect`
/// rend.
fn masked(method: &str, params: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    page["clips"][0]["mask"] = json!({ "shape": "ellipse" });
    outcome(&page, false)
}

/// Glisser le centre du masque d'un dixième de l'image vers la droite le
/// porte à 60, en un seul `set_clip { mask }`, le clip immobile.
///
/// Tue, dans `window/monitor/veil.rs` : le glissé pris par le cadre, qui
/// déplacerait le clip, un centre écrit en pixels, ou chaque image.
#[test]
fn dragging_the_mask_center_moves_it_in_hundredths() -> TestResult {
    let mut shown = first(masked)?;
    let frame = shown
        .harness
        .query_by_label(BODY)
        .ok_or("pas de cadre")?
        .rect();
    let from: Pos2 = shown
        .harness
        .query_by_label("Centre du masque")
        .ok_or("pas de poignée")?
        .rect()
        .center();
    let to = from + vec2(frame.width() / 10.0, 0.0);
    let harness = &mut shown.harness;
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    harness.hover_at(to);
    harness.step();
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    shown.harness.drop_at(to);
    shown.harness.step();
    shown.until_answered()?;
    let mask = json!({ "shape": "ellipse", "x": 60, "y": 50, "width": 50, "height": 50,
                       "feather": 0, "invert": false });
    let expected = json!({ "op": "set_clip", "clip_id": "6", "mask": mask });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}
