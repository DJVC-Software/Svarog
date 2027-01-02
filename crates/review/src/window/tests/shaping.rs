//! La bibliothèque de transitions dans la fenêtre (SV-444) : le panneau
//! « Transitions » et ses vignettes, une vignette lâchée sur une coupe, le
//! clic droit sur une coupe, et l'inspecteur de la transition choisie,
//! chacun en un seul `timeline_edit`.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : sur V1 (piste
//! 4), la coupe de 3 s, à 120 pixels, porte un fondu enchaîné d'une
//! demi-seconde. 40 pixels par seconde.

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::mouse::{accepts, edits, on, quiet};
use super::selection::from_menu;
use super::titles::retype;
use super::{Shown, TestResult};

/// Les noms des vingt-trois vignettes, écrits à la main.
const NAMES: [&str; 23] = [
    "Fondu enchaîné",
    "Fondu au noir",
    "Fondu au blanc",
    "Dissolution",
    "Volet gauche",
    "Volet droit",
    "Volet haut",
    "Volet bas",
    "Glissement gauche",
    "Glissement droit",
    "Glissement haut",
    "Glissement bas",
    "Poussée gauche",
    "Poussée droite",
    "Poussée haut",
    "Poussée bas",
    "Zoom",
    "Cercle ouvrant",
    "Cercle fermant",
    "Flou",
    "Pixels",
    "Rideau horizontal",
    "Rideau vertical",
];

/// La coupe de 3 s de V1, telle que sa prise se nomme.
pub(super) const CUT: &str = "Coupe de V1 à 00:00:03.000";

/// La fenêtre large, ses pistes montrées.
fn wide() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    Ok(shown)
}

/// La fenêtre large, l'onglet « Transitions » ouvert.
fn opened() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = wide()?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Transitions")
        .click();
    shown.harness.step();
    Ok(shown)
}

/// La vignette `name` portée jusqu'en `to`, sans relâcher.
pub(super) fn carry(shown: &mut Shown, name: &str, to: Pos2) {
    let from = shown
        .harness
        .get_by_role_and_label(Role::Button, name)
        .rect()
        .center();
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    shown.harness.hover_at(to);
    shown.harness.step();
    shown.harness.step();
}

#[test]
fn the_transitions_tab_shows_one_tile_per_shape() -> TestResult {
    let shown = opened()?;
    for name in NAMES {
        let tiles = shown
            .harness
            .query_all_by_role_and_label(Role::Button, name);
        assert_eq!(tiles.count(), 1, "« {name} »");
    }
    Ok(())
}

/// LE CRITÈRE : « Volet gauche » lâché près de la coupe de 3 s pose un
/// volet depuis la gauche, à la durée du fondu qu'il remplace.
///
/// La mutation qu'elle tue, dans `window/timeline/joint.rs` : la forme
/// portée jamais lue au relâchement.
#[test]
fn a_tile_dropped_near_a_cut_sends_its_shape_at_the_cut() -> TestResult {
    let mut shown = opened()?;
    let near = on(&shown, "V1", 128.0)?;
    carry(&mut shown, "Volet gauche", near);
    shown.harness.drop_at(near);
    shown.harness.step();
    shown.until_answered()?;
    let wipe = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                       "kind": "wipe_from_left", "duration": "1/2" });
    assert_eq!(edits(&shown), [wipe]);
    Ok(())
}

/// Lâchée au milieu de plan1, loin de toute coupe, la vignette n'envoie
/// rien.
#[test]
fn a_tile_released_far_from_a_cut_sends_nothing() -> TestResult {
    let mut shown = opened()?;
    let far = on(&shown, "V1", 60.0)?;
    carry(&mut shown, "Zoom", far);
    shown.harness.drop_at(far);
    shown.harness.step();
    // Le moniteur demande ses images : seules les écritures se comptent.
    quiet(&shown);
    shown.harness.step();
    assert_eq!(edits(&shown), Vec::<serde_json::Value>::new());
    Ok(())
}

/// Le clic droit sur la coupe, puis « Zoom » : la forme change, la durée
/// reste.
#[test]
fn the_cut_menu_changes_the_shape_and_keeps_the_duration() -> TestResult {
    let mut shown = wide()?;
    from_menu(&mut shown, CUT, "Zoom")?;
    let zoom = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                       "kind": "zoom_in", "duration": "1/2" });
    assert_eq!(edits(&shown), [zoom]);
    Ok(())
}

/// « Retirer la transition » du menu de la coupe : un seul retrait.
#[test]
fn the_cut_menu_takes_the_transition_off() -> TestResult {
    let mut shown = wide()?;
    from_menu(&mut shown, CUT, "Retirer la transition")?;
    let off = json!({ "op": "remove_transition", "track_id": "4", "at": "3/1" });
    assert_eq!(edits(&shown), [off]);
    Ok(())
}

/// Un clic sur la transition la montre à l'inspecteur ; sa durée tapée
/// part en un `set_transition` qui garde la forme.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : le clic sur une coupe
/// jamais rendu en transition choisie, et l'inspecteur reste vide.
#[test]
fn a_clicked_transition_is_retimed_from_the_inspector() -> TestResult {
    let mut shown = opened()?;
    shown.harness.get_by_label(CUT).click();
    shown.harness.step();
    shown.harness.step();
    assert!(
        shown.shows("Retirer la transition"),
        "l'inspecteur est vide"
    );
    retype(&mut shown, "Durée (s)", "1")?;
    let longer = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                         "kind": "cross_fade", "duration": "1/1" });
    assert_eq!(edits(&shown), [longer]);
    Ok(())
}
