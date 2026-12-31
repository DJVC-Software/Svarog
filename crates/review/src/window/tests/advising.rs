//! La section « Avant de publier » de l'onglet Contrôle (SV-439), contre
//! le bouchon de `checking.rs` : les conseils se lisent sous les alertes
//! avec leur source, un clic mène à l'endroit concerné, un constat mesuré
//! passe devant le consensus, et les onglets du panneau tiennent sur une
//! ligne.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use svarog_timeline::Timecode;

use super::checking::{checked, sent, settle};
use super::{Shown, TestResult};
use crate::client::tests::bench::{Bench, like_main};
use crate::client::tests::stub::{Answers, Mode};
use crate::domain::ItemId;
use crate::insight::{Lesson, Lessons, Taught};
use crate::window::checks::{BEFORE, CHECKS};

#[test]
fn the_tips_are_listed_under_the_alerts_with_their_source() -> TestResult {
    let shown = checked()?;
    assert!(shown.shows(BEFORE));
    let zone = shown
        .harness
        .query_by_label_contains("Zones de l'interface");
    assert!(zone.is_some(), "le conseil des zones se lit");
    let sourced = shown.harness.query_all_by_label_contains("consensus 2026");
    assert_eq!(sourced.count(), 3, "chaque conseil dit sa source");
    assert!(
        shown.shows("2 alertes du contrôle du mix"),
        "la pastille ne compte que les alertes"
    );
    Ok(())
}

#[test]
fn a_click_on_a_tip_moves_the_playhead_and_selects_its_layer() -> TestResult {
    let mut shown = checked()?;
    shown
        .harness
        .get_by_label_contains("Zones de l'interface")
        .click();
    shown.harness.run_steps(2);
    let window = shown.harness.state().as_ref().ok_or("fenêtre")?;
    assert_eq!(window.sight.playhead, Timecode::new(4, 1)?);
    assert_eq!(window.hand.chosen(), [ItemId("12".to_owned())]);
    Ok(())
}

#[test]
fn a_keyword_and_a_caption_go_with_the_check() -> TestResult {
    let mut shown = checked()?;
    let field = shown
        .harness
        .get_by_role_and_label(Role::TextInput, "Mot-clé");
    field.focus();
    field.type_text("café");
    shown.harness.run_steps(2);
    // Le contrôle rendu peut faire relire le montage : « Contrôler » ne
    // repart qu'une fois la fenêtre libre.
    settle(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Contrôler")
        .click();
    shown.harness.step();
    settle(&mut shown)?;
    let last = sent(&shown).pop().ok_or("contrôle")?;
    assert_eq!(last["keyword"], json!("café"));
    assert_eq!(last.get("caption"), None, "une légende vide ne part pas");
    Ok(())
}

#[test]
fn a_lesson_measured_on_the_posts_wins_over_the_consensus() -> TestResult {
    let mut shown = checked()?;
    let lesson = Lesson {
        network: Some("tiktok".to_owned()),
        factor: Taught::Duration,
        level: "moins de 15 s".to_owned(),
        effect: 1.8,
        with: 14,
        without: 11,
    };
    shown
        .harness
        .state_mut()
        .as_mut()
        .ok_or("fenêtre")?
        .learn(Lessons(vec![lesson]));
    shown.harness.run_steps(2);
    let measured = shown
        .harness
        .query_by_label_contains("mesuré sur tes posts");
    assert!(measured.is_some(), "la durée dit son constat");
    let said = shown
        .harness
        .query_by_label_contains("moins de 15 s : ×1,8");
    assert!(said.is_some());
    Ok(())
}

#[test]
fn the_left_tabs_hold_on_one_row_at_1280() -> TestResult {
    let bench = Bench::serving(Mode::Serve, Answers::Each(like_main))?;
    let mut shown = Shown::framed(bench, vec2(1_280.0, 720.0));
    shown.until_shown("Voix")?;
    let row = |label: &str| {
        let node = shown.harness.get_by_role_and_label(Role::Button, label);
        node.rect().center().y
    };
    assert!(
        (row("Médias") - row(CHECKS)).abs() < 1.0,
        "Contrôle sur la ligne de Médias"
    );
    Ok(())
}
