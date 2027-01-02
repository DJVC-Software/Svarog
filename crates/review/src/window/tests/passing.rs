//! Les transitions d'un paquet dans la fenêtre (SV-552) : rangées sous
//! leur paquet dans l'onglet Transitions et dans la liste « Forme » de
//! l'inspecteur, posées par leur référence, et dites manquantes quand le
//! paquet n'est plus là.
//!
//! Le paquet est le vrai Transitions+ du dépôt ; le projet, celui de
//! `mouse.rs` : sur V1 (piste 4), la coupe de 3 s, à 120 pixels, porte un
//! fondu d'une demi-seconde.

use std::error::Error as StdError;
use std::fs;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on};
use super::shaping::{CUT, carry};
use super::titles::retype;
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::{Reply, Script};
use crate::extension::tests::scratch::Dir;
use crate::extension::{Offers, scan};

/// La référence de la diagonale depuis le haut-gauche, sur le fil.
fn diagonal() -> Value {
    json!({ "extension": "transitions-plus", "transition": "diagonale-haut-gauche" })
}

/// Les transitions du paquet Transitions+ du dépôt, offertes.
pub(super) fn plus() -> Result<Offers, Box<dyn StdError>> {
    let dir = Dir::new("fenetre-transitions-plus")?;
    let root = env!("CARGO_MANIFEST_DIR");
    let manifest = format!("{root}/../../examples/extensions/transitions-plus/extension.toml");
    fs::create_dir_all(dir.join("transitions-plus"))?;
    fs::copy(manifest, dir.join("transitions-plus/extension.toml"))?;
    Ok(Offers::of(&scan(&dir.0)))
}

/// [`accepts`], la coupe de 3 s portant la diagonale du paquet.
fn diagonal_at_three(method: &str, params: &Value) -> Reply {
    if params["name"] != "timeline_inspect" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    if let Some(fades) = page["transitions"].as_array_mut() {
        for fade in fades.iter_mut().filter(|fade| fade["at"] == "3/1") {
            fade["kind"] = diagonal();
        }
    }
    outcome(&page, false)
}

/// La fenêtre large servie par `script`, `offers` offertes, l'onglet
/// Transitions ouvert.
pub(super) fn opened(script: Script, offers: Offers) -> Result<Shown, Box<dyn StdError>> {
    let mut shown = Shown::wide(script)?;
    if let Some(window) = shown.harness.state_mut() {
        window.offers = offers;
    }
    shown.until_shown("V1")?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Transitions")
        .click();
    shown.harness.step();
    Ok(shown)
}

/// La coupe de 3 s choisie : l'inspecteur la montre.
fn picked(shown: &mut Shown) {
    shown.harness.get_by_label(CUT).click();
    shown.harness.step();
    shown.harness.step();
}

#[test]
fn the_package_transitions_follow_the_core_ones_under_their_package() -> TestResult {
    let shown = opened(accepts, plus()?)?;
    let top = |label: &str| {
        shown
            .harness
            .query_by_label(label)
            .map(|node| node.rect().min.y)
    };
    let (last, owner) = (top("Rideau vertical"), top("Transitions+"));
    let first = top("Diagonale haut gauche");
    assert!(last.is_some() && owner.is_some() && first.is_some());
    assert!(
        last < owner && owner < first,
        "{last:?} {owner:?} {first:?}"
    );
    for name in ["Vent droit", "Fondu en gris", "Balayage radial"] {
        let tiles = shown
            .harness
            .query_all_by_role_and_label(Role::Button, name);
        assert_eq!(tiles.count(), 1, "« {name} »");
    }
    Ok(())
}

/// La mutation qu'elle tue, dans `window/shapes.rs` : la vignette d'un
/// paquet qui porterait la forme de celle qu'elle rappelle.
#[test]
fn a_package_tile_dropped_on_a_cut_sends_its_reference() -> TestResult {
    let mut shown = opened(accepts, plus()?)?;
    // Sous les vingt-trois du cœur : amenée dans la vue d'abord.
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Diagonale haut gauche")
        .scroll_to_me();
    shown.harness.run_steps(20);
    let near = on(&shown, "V1", 128.0)?;
    carry(&mut shown, "Diagonale haut gauche", near);
    shown.harness.drop_at(near);
    shown.harness.step();
    shown.until_answered()?;
    let set = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                      "kind": diagonal(), "duration": "1/2" });
    assert_eq!(edits(&shown), [set]);
    Ok(())
}

#[test]
fn the_shape_list_offers_the_package_under_its_title() -> TestResult {
    let mut shown = opened(accepts, plus()?)?;
    picked(&mut shown);
    shown
        .harness
        .get_by_role_and_label(Role::ComboBox, "Forme")
        .click();
    shown.harness.run_steps(2);
    // L'intertitre du panneau, et celui de la liste ouverte.
    let owners = shown.harness.query_all_by_label("Transitions+").count();
    assert_eq!(owners, 2, "pas d'intertitre de paquet dans la liste");
    // Plus bas que les sept lignes d'un `ComboBox` d'egui, et que l'écran :
    // la liste défile jusqu'à elle, et le clic la prend.
    let entry = "Vent droit · Transitions+";
    shown.harness.get_by_label(entry).scroll_to_me();
    shown.harness.run_steps(20);
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
    shown.until_answered()?;
    let wind = json!({ "extension": "transitions-plus", "transition": "vent-droite" });
    let set = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                      "kind": wind, "duration": "1/2" });
    assert_eq!(edits(&shown), [set]);
    Ok(())
}

/// Le paquet désinstallé : la transition se dit manquante, rendue en
/// fondu, et sa durée change sans perdre sa référence.
#[test]
fn a_transition_of_a_missing_package_says_so_and_keeps_its_reference() -> TestResult {
    let mut shown = opened(diagonal_at_three, Offers::default())?;
    picked(&mut shown);
    assert!(shown.shows("Manquante · transitions-plus"));
    assert!(shown.shows("Paquet absent : rendue en fondu enchaîné"));
    retype(&mut shown, "Durée (s)", "1")?;
    let longer = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                         "kind": diagonal(), "duration": "1/1" });
    assert_eq!(edits(&shown), [longer]);
    Ok(())
}
