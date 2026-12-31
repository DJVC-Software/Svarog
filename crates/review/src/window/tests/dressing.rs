//! L'habillage d'un titre dans l'inspecteur (SV-423) : les vignettes de
//! modèles, le gras et les placements d'un clic, les réglages glissés au
//! relâchement, chacun un seul `text_layer_edit { op: "update" }`.
//!
//! Le projet est celui de `titles.rs`, où « Ouverture », le calque 12,
//! porte en plus l'habillage que rend un serveur de SV-423 : corps de 48,
//! une ombre rouge à moitié opaque de 2 et 2 pixels, ni gras, ni
//! interligne, ni marge, au tiers inférieur de l'image.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, press, release};
use super::titles::{choose, layer_edits, titled};
use super::{Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// La page de `titles.rs`, « Ouverture » habillé.
fn dressed(page: &mut Value) {
    titled(page);
    let style = json!({
        "font_family": "DejaVu Sans", "size_px": 48, "color": "#ffffffff",
        "outline": null, "background": null, "align": "center", "bold": false,
        "shadow": { "color": "#ff000080", "offset_x_px": 2, "offset_y_px": 2 },
        "line_spacing_px": 0, "box_padding_px": 0,
    });
    page["layers"][0]["style"] = style;
    page["layers"][0]["anchor"] = json!("center");
    page["layers"][0]["position"] = json!({ "x": "1/2", "y": "2/3" });
}

/// Le projet habillé ; chaque écriture aboutit, la relecture inchangée.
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
fn chosen() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(dressing)?;
    shown.until_shown("Générique")?;
    choose(&mut shown, "Ouverture")?;
    Ok(shown)
}

/// Un clic sur le bouton `label`, puis la réponse.
fn click(shown: &mut Shown, label: &str) -> TestResult {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
    shown.until_answered()
}

/// La vignette « `TikTok` » envoie un seul `update` qui pose ce modèle.
///
/// La mutation qu'elle tue, dans `window/inspector/text.rs` : le clic
/// d'une vignette jamais lu, ou rangé sous un autre modèle.
#[test]
fn the_tiktok_thumbnail_sends_one_update_with_its_preset() -> TestResult {
    let mut shown = chosen()?;
    click(&mut shown, "TikTok")?;
    let update = json!({ "op": "update", "layer_id": "12", "preset": "tiktok" });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}

/// « Gras » envoie un seul `update` d'un style qui ne nomme que le gras.
#[test]
fn gras_sends_one_update_of_the_weight_alone() -> TestResult {
    let mut shown = chosen()?;
    click(&mut shown, "Gras")?;
    let style = json!({ "bold": true });
    let update = json!({ "op": "update", "layer_id": "12", "style": style });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}

/// « Haut » envoie un seul `update` du placement ; « Tiers inf. », que
/// le calque occupe déjà, n'envoie rien.
///
/// La mutation qu'elle tue, dans `domain/edit/dress.rs` : un placement
/// déjà tenu renvoyé au serveur.
#[test]
fn a_placement_is_sent_once_and_the_held_one_not_at_all() -> TestResult {
    let mut shown = chosen()?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Tiers inf.")
        .click();
    shown.harness.step();
    assert!(layer_edits(&shown).is_empty(), "{:?}", layer_edits(&shown));
    click(&mut shown, "Haut")?;
    let update = json!({ "op": "update", "layer_id": "12", "placement": "top" });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}

/// Glisser « Ombre X » de 16 points vers la droite la porte de 2 à 6
/// pixels, en un seul `update` au relâchement, dans la couleur d'ombre du
/// calque, les autres réglages tels qu'il les porte.
///
/// La mutation qu'elle tue, dans `domain/edit/dress.rs` : l'ombre
/// envoyée dans la couleur par défaut, et le rouge du calque perdu.
#[test]
fn dragging_the_shadow_sends_one_update_in_the_shadow_color_on_release() -> TestResult {
    let mut shown = chosen()?;
    let from = shown
        .harness
        .query_all_by_label("Ombre X")
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or("pas de réglage Ombre X")?
        .rect()
        .center();
    press(&mut shown, from, &[8.0, 16.0]);
    assert!(layer_edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + vec2(16.0, 0.0));
    shown.until_answered()?;
    let shadow = json!({ "color": "#ff000080", "offset_x_px": 6, "offset_y_px": 2 });
    let style = json!({
        "size_px": 48, "shadow": shadow, "line_spacing_px": 0, "box_padding_px": 0,
    });
    let update = json!({ "op": "update", "layer_id": "12", "style": style });
    assert_eq!(layer_edits(&shown), [update]);
    Ok(())
}
