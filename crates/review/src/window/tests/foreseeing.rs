//! La prévision du brouillon dans « Avant de publier » (SV-463), contre
//! le bouchon de `checking.rs` : elle se lit en fréquences naturelles
//! avec ce que le montage n'explique pas, un levier mène à l'endroit du
//! montage — celui de l'ouverture au début —, celui du créneau règle le
//! créneau prévu et refait le contrôle, le créneau prévu part avec le
//! contrôle, et sous trente posts l'écran dit pourquoi rien n'est prévu.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_timeline::Timecode;

use super::TestResult;
use super::checking::{checked, checked_with, scarce, sent, settle};
use crate::domain::ItemId;
use crate::window::checks::{DAY, FORESEEN, RUN, SLOT};

#[test]
fn the_forecast_reads_in_natural_frequencies_with_its_warning() -> TestResult {
    let shown = checked()?;
    assert!(shown.shows(&format!("{FORESEEN} TikTok")));
    let said = "8 fois sur 10, un post comme ça fait entre ×0,6 et ×2,4 de ton ordinaire";
    assert!(shown.harness.query_by_label_contains(said).is_some());
    let warned = shown
        .harness
        .query_by_label_contains("Le montage n'explique qu'une partie : sur tes 42 posts");
    assert!(warned.is_some(), "l'avertissement dit la part expliquée");
    let lever = shown
        .harness
        .query_by_label_contains("va avec ×1,6 tes vues (×1,3 à ×2,0, à 80\u{a0}%) · probable");
    assert!(lever.is_some(), "le levier dit son effet et son mot");
    Ok(())
}

#[test]
fn a_click_on_a_lever_leads_to_its_place_in_the_montage() -> TestResult {
    let mut shown = checked()?;
    shown
        .harness
        .get_by_label_contains("Durée : 15 à 30 s")
        .click();
    shown.harness.run_steps(2);
    let window = shown.harness.state().as_ref().ok_or("fenêtre")?;
    assert_eq!(window.sight.playhead, Timecode::new(11, 1)?);
    assert_eq!(window.hand.chosen(), [ItemId("9".to_owned())]);
    Ok(())
}

#[test]
fn a_click_on_the_opening_lever_leads_to_the_start() -> TestResult {
    let mut shown = checked()?;
    shown
        .harness
        .get_by_label_contains("Durée : 15 à 30 s")
        .click();
    shown.harness.run_steps(2);
    shown
        .harness
        .get_by_label_contains("Ouverture, accroche : Question directe")
        .click();
    shown.harness.run_steps(2);
    let window = shown.harness.state().as_ref().ok_or("fenêtre")?;
    assert_eq!(
        window.sight.playhead,
        Timecode::ZERO,
        "le début de la timeline"
    );
    Ok(())
}

#[test]
fn a_click_on_the_slot_lever_plans_it_and_checks_again() -> TestResult {
    let mut shown = checked()?;
    let before = sent(&shown).len();
    shown
        .harness
        .get_by_label_contains("Créneau : mardi 18–21 h")
        .click();
    settle(&mut shown)?;
    shown.harness.run_steps(2);
    let asked = sent(&shown);
    assert_eq!(asked.len(), before + 1, "le contrôle est refait");
    let last = asked.last().ok_or("un contrôle")?;
    assert_eq!(last["slot"], json!({ "day": "tuesday", "hour": 18 }));
    let day = shown.harness.get_by_label(DAY);
    assert_eq!(
        day.value().as_deref(),
        Some("mardi"),
        "le créneau prévu se lit"
    );
    Ok(())
}

#[test]
fn the_planned_slot_goes_with_the_check() -> TestResult {
    let mut shown = checked()?;
    assert!(shown.shows(SLOT));
    shown.harness.get_by_label(DAY).click();
    shown.harness.run_steps(2);
    shown.harness.get_by_label("jeudi").click();
    shown.harness.run_steps(2);
    shown
        .harness
        .get_by_role_and_label(Role::Button, RUN)
        .click();
    settle(&mut shown)?;
    let asked = sent(&shown);
    let last = asked.last().ok_or("un contrôle")?;
    assert_eq!(last["slot"], json!({ "day": "thursday", "hour": 18 }));
    Ok(())
}

#[test]
fn under_thirty_posts_the_screen_says_nothing_is_foreseen() -> TestResult {
    let shown = checked_with(scarce)?;
    let said = "Rien n'est prévu : il faut 30 posts terminés sur ce réseau, il y en a 12.";
    assert!(shown.shows(said));
    assert!(
        shown
            .harness
            .query_by_label_contains("8 fois sur 10")
            .is_none(),
        "aucun chiffre"
    );
    Ok(())
}
