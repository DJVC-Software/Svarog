//! Les graphiques de la Vue d'ensemble (SV-425), sur un faux Buffer : ce
//! que la courbe dit au survol, selon la mesure et le découpage choisis,
//! et la carte d'une période sans post.

use egui::accesskit::Role;
use egui::pos2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::TestResult;
use super::analytics::{opened, settle, two_accounts};
use crate::buffer::tests::{Fake, world};
use crate::tabs::Tabs;

/// La place des valeurs à gauche du cadre de la courbe, et à droite.
const LEFT: f32 = 64.0;
const RIGHT: f32 = 12.0;

/// Survole la courbe nommée `label` sur le jour `index` des `count` de la
/// période.
fn hover_day(harness: &mut Harness<'_, Tabs>, label: &str, (index, count): (usize, usize)) {
    harness.get_by_label(label).scroll_to_me();
    harness.run();
    let rect = harness.get_by_label(label).rect();
    let width = rect.width() - LEFT - RIGHT;
    #[allow(clippy::cast_precision_loss)]
    let x = rect.left() + LEFT + width * index as f32 / (count - 1) as f32;
    harness.hover_at(pos2(x, rect.center().y));
    harness.run();
}

/// Clique le bouton `label`, que d'autres libellés de la page portent
/// aussi.
fn press(harness: &mut Harness<'_, Tabs>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run();
}

#[test]
fn hovering_the_curve_tells_the_day_and_its_value() -> TestResult {
    let (mut harness, _runtime) = opened(&["cle"], two_accounts())?;
    settle(&mut harness);
    // La relève est le vendredi 15 janvier 2027 ; le post de la veille,
    // 1 500 vues, est l'avant-dernier des trente jours.
    hover_day(&mut harness, "Courbe : Vues par jour", (28, 30));
    assert!(
        harness
            .query_by_label("jeu. 14 janv. · 1\u{a0}500 vues")
            .is_some()
    );
    Ok(())
}

#[test]
fn choosing_a_measure_changes_the_curve() -> TestResult {
    let (mut harness, _runtime) = opened(&["cle"], two_accounts())?;
    settle(&mut harness);
    press(&mut harness, "Réactions");
    assert!(harness.query_by_label("Courbe : Vues par jour").is_none());
    hover_day(&mut harness, "Courbe : Réactions par jour", (28, 30));
    assert!(
        harness
            .query_by_label("jeu. 14 janv. · 150 réactions")
            .is_some()
    );
    Ok(())
}

#[test]
fn split_by_account_the_curve_names_each_account_that_posted() -> TestResult {
    let (mut harness, _runtime) = opened(&["cle"], two_accounts())?;
    settle(&mut harness);
    press(&mut harness, "Par compte");
    hover_day(&mut harness, "Courbe : Vues par jour", (28, 30));
    // La date en tête de la bulle, et celle du post parmi les meilleurs.
    assert_eq!(super::count(&harness, "jeu. 14 janv."), 2);
    assert!(
        harness
            .query_by_label("tiktok-djvc · 1\u{a0}500 vues")
            .is_some()
    );
    // Le compte qui n'a rien publié n'a pas de ligne.
    assert!(harness.query_by_label("insta-djvc · 0 vues").is_none());
    Ok(())
}

#[test]
fn a_period_without_a_post_says_so_instead_of_drawing() -> TestResult {
    let fake = Fake::new(world(&[("tiktok-djvc", "tiktok")], &[]));
    let (mut harness, _runtime) = opened(&["cle"], fake)?;
    settle(&mut harness);
    assert!(
        harness
            .query_by_label("Pas encore de post sur la période")
            .is_some()
    );
    assert!(harness.query_by_label("Courbe : Vues par jour").is_none());
    assert!(harness.query_by_label("Meilleurs posts").is_none());
    Ok(())
}
