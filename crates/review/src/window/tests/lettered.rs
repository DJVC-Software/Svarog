//! Le texte choisi pris sur le moniteur (SV-426) : déplacé, aimanté,
//! grandi par son coin, récrit d'un double-clic, chaque geste un seul
//! `text_layer_edit` au relâchement ou à la validation.
//!
//! Le projet est celui de `titles.rs`, où « Ouverture », le calque 12, de
//! 0 à 2 s, est habillé : 64 pixels, ancré en son centre au milieu de
//! l'image. La tête de lecture reste en zéro : il est à l'image.

use egui::{Key, Pos2, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, idle, press, quiet, rect, release};
use super::titles::{choose, layer_edits, titled};
use super::{Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;
use crate::window::monitor::{BODY, CORNER};

/// La page de `titles.rs`, « Ouverture » habillé et centré.
fn dressed(page: &mut Value) {
    titled(page);
    page["layers"][0]["style"] = json!({
        "font_family": "Noto Sans", "size_px": 64, "color": "#ffffffff",
        "outline": null, "background": null, "align": "center", "bold": false,
        "shadow": null, "line_spacing_px": 0, "box_padding_px": 0,
    });
    page["layers"][0]["anchor"] = json!("center");
    page["layers"][0]["position"] = json!({ "x": "1/2", "y": "1/2" });
}

/// Le projet habillé ; chaque écriture aboutit.
fn dressing(method: &str, params: &Value) -> Reply {
    let written = json!({
        "created_layer_ids": [], "duration": "11/1",
        "duration_display": "00:00:11.000", "history_position": 1,
    });
    match params["name"].as_str() {
        Some("timeline_inspect") => served(dressed),
        Some("text_layer_edit") => outcome(&written, false),
        _ => accepts(method, params),
    }
}

/// La fenêtre large, « Ouverture » choisi.
pub(super) fn chosen() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(dressing)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    shown.until_shown(BODY)?;
    Ok(shown)
}

/// Un glissé de `from` de `by` en dix pas, puis le relâchement.
fn drag(shown: &mut Shown, from: Pos2, by: Vec2) {
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    for step in 1..=10_u8 {
        shown.harness.hover_at(from + by * f32::from(step) / 10.0);
        shown.harness.step();
    }
    shown.harness.drop_at(from + by);
    shown.harness.step();
}

/// Deux clics en `at`, le pointeur resté là.
fn double_click(shown: &mut Shown, at: Pos2) {
    for _ in 0..2 {
        press(shown, at, &[]);
        release(shown, at);
    }
    shown.harness.hover_at(at + vec2(0.0, 400.0));
    shown.harness.run_steps(3);
}

/// Le bloc déplacé vers la droite part en un seul `update` au
/// relâchement : sa position neuve, sa hauteur aimantée au milieu, son
/// corps gardé.
///
/// La mutation qu'elle tue, dans `window/monitor/lettered.rs` : le
/// relâchement qui n'écrit rien, ou qui écrit la position de départ.
#[test]
fn dragging_the_block_sends_one_update_of_its_position_and_size() -> TestResult {
    let mut shown = chosen()?;
    let center = rect(&shown, BODY)?.center();
    drag(&mut shown, center, vec2(120.0, 3.0));
    shown.until_answered()?;
    let written = layer_edits(&shown);
    assert_eq!(written.len(), 1, "{written:?}");
    let update = &written[0];
    assert_eq!(update["op"], json!("update"));
    assert_eq!(update["layer_id"], json!("12"));
    assert_eq!(update["position"]["y"], json!("1/2"), "{update}");
    assert_ne!(update["position"]["x"], json!("1/2"), "{update}");
    assert_eq!(update["style"], json!({ "size_px": 64 }));
    Ok(())
}

/// Un bloc lâché à trois points du milieu s'y colle : il n'a pas bougé,
/// et rien ne part.
///
/// La mutation qu'elle tue, dans `window/monitor/block.rs` : l'aimant
/// retiré.
#[test]
fn a_block_dropped_next_to_the_middle_snaps_back_and_sends_nothing() -> TestResult {
    let mut shown = chosen()?;
    idle(&mut shown)?;
    let center = rect(&shown, BODY)?.center();
    drag(&mut shown, center, vec2(3.0, -2.0));
    assert!(quiet(&shown), "{:?}", shown.stub.record().requests);
    assert!(layer_edits(&shown).is_empty());
    Ok(())
}

/// Le coin tiré vers l'extérieur grandit le corps, le bloc restant centré
/// sur son ancre.
///
/// La mutation qu'elle tue, dans `window/monitor/lettered.rs` : le coin
/// qui déplace au lieu de grandir.
#[test]
fn pulling_the_corner_grows_the_size_around_the_anchor() -> TestResult {
    let mut shown = chosen()?;
    let corner = rect(&shown, CORNER)?.center();
    drag(&mut shown, corner, vec2(40.0, 20.0));
    shown.until_answered()?;
    let written = layer_edits(&shown);
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0]["position"], json!({ "x": "1/2", "y": "1/2" }));
    let size = written[0]["style"]["size_px"]
        .as_u64()
        .ok_or("corps absent")?;
    assert!(size > 64, "{size}");
    Ok(())
}

/// Un double-clic ouvre le champ sur l'image ; Entrée envoie le texte
/// tapé en un seul `update`.
///
/// La mutation qu'elle tue, dans `window/monitor/lettered.rs` : le champ
/// validé sans écrire, ou écrit à chaque frappe.
#[test]
fn a_double_click_types_on_the_picture_and_enter_sends_it() -> TestResult {
    let mut shown = chosen()?;
    let block = rect(&shown, BODY)?;
    let center = block.center();
    double_click(&mut shown, center);
    // Sans police, le harnais ne mesure aucun glyphe et le curseur revient
    // en tête du champ : « Ouverture » s'efface par la droite.
    for _ in "Ouverture".chars() {
        shown.harness.key_press(Key::Delete);
    }
    let field = shown
        .harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| (node.rect().min - block.min).length() < 4.0)
        .ok_or("pas de champ sur l'image")?;
    field.type_text("Salut");
    shown.harness.step();
    assert!(layer_edits(&shown).is_empty(), "écrit pendant la frappe");
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()?;
    let expected = json!({ "op": "update", "layer_id": "12", "content": "Salut" });
    assert_eq!(layer_edits(&shown), [expected]);
    Ok(())
}

/// Échap ferme le champ sans rien écrire, et le bloc revient.
///
/// La mutation qu'elle tue, dans `window/monitor/lettered.rs` : Échap qui
/// valide.
#[test]
fn escape_closes_the_field_without_writing() -> TestResult {
    let mut shown = chosen()?;
    let center = rect(&shown, BODY)?.center();
    double_click(&mut shown, center);
    shown.harness.key_press(Key::Delete);
    shown.harness.step();
    shown.harness.key_press(Key::Escape);
    shown.harness.run_steps(3);
    assert!(layer_edits(&shown).is_empty());
    assert!(
        shown.harness.query_by_label(BODY).is_some(),
        "le bloc absent"
    );
    Ok(())
}
