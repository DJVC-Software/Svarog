//! Le bouton de lecture du moniteur (SV-384), sur la fenêtre que la lecture
//! de `playing.rs` suit, mais large, la seule qui montre le moniteur : le
//! même rendu, le même lecteur, Espace remplacé par un clic.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use svarog_timeline::Timecode;

use super::export::ticked;
use super::playing::{FILE, attached, reading, rendering, still};
use super::{Shown, TestResult};
use crate::domain::Reading;
use crate::window::monitor::{PLAY, STOP};

/// Un clic sur le bouton du moniteur qui porte `label`.
fn click(shown: &mut Shown, label: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
}

/// LE CRITÈRE : `Lire` lit le montage depuis la tête de lecture, comme
/// Espace ; le bouton devient `Arrêter`, qui arrête la lecture et lâche
/// le lecteur.
///
/// Les mutations qu'elle tue, dans `window/monitor/transport.rs` et
/// `window/asks.rs` : le clic jamais rendu en demande ; le bouton qui
/// reste `Lire` pendant la lecture.
#[test]
fn the_monitor_button_plays_from_the_playhead_then_stops() -> TestResult {
    let mut shown = Shown::wide_seeing(rendering)?;
    attached(&mut shown)?;
    click(&mut shown, PLAY);
    ticked(&mut shown, |shown| still(shown).is_some())?;
    assert_eq!(shown.tapes.plays(), [(FILE.to_owned(), Timecode::ZERO)]);
    click(&mut shown, STOP);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    // Le clic se lit après la lecture menée dans la même image : le
    // lecteur est lâché à la suivante.
    ticked(&mut shown, |shown| shown.tapes.stopped() == 1)?;
    let again = shown.harness.query_by_role_and_label(Role::Button, PLAY);
    assert!(again.is_some(), "Lire absent à l'arrêt");
    Ok(())
}
