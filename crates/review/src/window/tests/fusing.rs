//! Le menu « Fusion » de la carte Transformation (SV-521) : un mode
//! choisi part en un seul `set_clip`, la transformation entière, le mode
//! écrit même quand il revient au normal.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, l'image neutre.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::framing::chosen;
use super::mouse::edits;
use super::{Shown, TestResult};

/// Le menu « Fusion » ouvert, amené dans la vue, puis le mode `title`
/// choisi.
pub(super) fn choose(shown: &mut Shown, title: &str) -> TestResult {
    let menu = |shown: &Shown| {
        shown
            .harness
            .query_all_by_label("Fusion")
            .find(|node| node.accesskit_node().role() == Role::ComboBox)
            .map(|node| node.accesskit_node().id())
    };
    let id = menu(shown).ok_or("pas de menu « Fusion »")?;
    shown.harness.get_by(|node| node.id() == id).scroll_to_me();
    shown.harness.run_steps(20);
    shown.harness.get_by(|node| node.id() == id).click();
    shown.harness.run_steps(2);
    // Fermé, le menu montre déjà le mode en place : l'entrée est le
    // dernier nœud qui le nomme, dans la liste ouverte.
    let entry = shown
        .harness
        .query_all_by_label(title)
        .rfind(|node| node.accesskit_node().role() != Role::ComboBox)
        .ok_or_else(|| format!("pas d'entrée « {title} »"))?;
    entry.click();
    shown.harness.step();
    Ok(())
}

/// La mutation qu'elle tue, dans `window/inspector/fusion.rs` : le mode
/// jamais envoyé, rangé sous un autre nom, ou envoyé sans le reste de la
/// transformation.
#[test]
fn choosing_a_mode_sends_one_whole_transform() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    choose(&mut shown, "Lumière douce")?;
    shown.until_answered()?;
    let transform = json!({
        "x": 0, "y": 0, "scale": 100, "rotation": 0, "opacity": 100,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0,
        "blend": "soft_light"
    });
    let expected = json!({ "op": "set_clip", "clip_id": "7", "transform": transform });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le mode en place n'envoie rien : le choisir à nouveau n'est pas un
/// geste.
#[test]
fn choosing_the_mode_in_place_sends_nothing() -> TestResult {
    let mut shown = chosen("V1", 180.0)?;
    choose(&mut shown, "Normal")?;
    shown.harness.run_steps(4);
    assert!(edits(&shown).is_empty(), "{:?}", edits(&shown));
    Ok(())
}
