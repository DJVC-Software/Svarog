//! La Vue d'ensemble de Diffusion et les clés de Connexions, sur un faux
//! Buffer : ce que la vue montre d'une relève, de ses échecs, et d'une
//! relève qui tarde, la fenêtre dessinant toujours.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{NOW, TestResult, count, harness, runtime, tabs};
use crate::buffer::tests::{Fake, world};
use crate::buffer::{BufferError, BufferKeys};
use crate::tabs::{Tab, Tabs, TabsConfig};

const DAY: i64 = 86_400;
/// Ce que la page dit d'une relève partie.
const RUNNING: &str = "Relève en cours…";

/// Des clés, collées dans cet ordre.
fn keys(raw: &[&str]) -> Result<BufferKeys, Box<dyn std::error::Error>> {
    let mut keys = BufferKeys::default();
    for key in raw {
        keys.add(key)?;
    }
    Ok(keys)
}

/// Deux comptes : un `tiktok` qui a publié cette semaine et il y a vingt
/// jours, un `instagram` qui n'a rien publié.
pub(super) fn two_accounts() -> Fake {
    Fake::new(world(
        &[("tiktok-djvc", "tiktok"), ("insta-djvc", "instagram")],
        &[
            ("tiktok-djvc", NOW - DAY, 1_500.0, 150.0),
            ("tiktok-djvc", NOW - 20 * DAY, 2_500.0, 50.0),
        ],
    ))
}

/// Dessine jusqu'à ce que la relève soit rentrée, une seconde au plus.
pub(super) fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..100 {
        harness.run();
        if harness.query_by_label(RUNNING).is_none() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Diffusion ouverte, sur sa Vue d'ensemble, sur `fake`, avec `raw` pour
/// clés.
pub(super) fn opened(
    raw: &[&str],
    fake: Fake,
) -> Result<(Harness<'static, Tabs>, tokio::runtime::Runtime), Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let mut harness = harness(tabs(TabsConfig::default(), &runtime, keys(raw)?, fake));
    harness.get_by_label("Diffusion").click();
    harness.run();
    Ok((harness, runtime))
}

#[test]
fn the_overview_shows_the_totals_the_cards_the_ranking_and_the_time_of_the_figures() -> TestResult {
    let (mut harness, _runtime) = opened(&["cle"], two_accounts())?;
    settle(&mut harness);
    assert_eq!(harness.state().current(), Tab::Broadcast);
    // Les cartes et le classement nomment aussi Posts et Engagement.
    for label in [
        "Vues",
        "Réactions",
        "Commentaires",
        "Partages",
        "Posts",
        "Engagement",
    ] {
        assert!(count(&harness, label) >= 1, "{label}");
    }
    // Trente jours : les deux posts, 4 000 vues dans la tuile et la barre
    // du compte (SV-425), 2 000 par post dans la carte du compte et dans le
    // classement.
    assert_eq!(count(&harness, "4\u{a0}000"), 2);
    assert_eq!(count(&harness, "2\u{a0}000"), 2);
    // La carte, le classement, ses deux posts parmi les meilleurs, et
    // celui de la veille parmi ceux qui démarrent (SV-459).
    assert_eq!(count(&harness, "tiktok-djvc"), 5);
    assert_eq!(count(&harness, "insta-djvc"), 2);
    // Seul de son réseau : le compte médian, 100.
    assert_eq!(count(&harness, "100"), 1);
    assert!(
        harness
            .query_by_label_contains("Chiffres relevés le ")
            .is_some()
    );
    Ok(())
}

#[test]
fn seven_days_count_only_the_last_week_and_give_the_trend() -> TestResult {
    let (mut harness, _runtime) = opened(&["cle"], two_accounts())?;
    settle(&mut harness);
    harness.get_by_label("7 jours").click();
    harness.run();
    // Le total des vues, et les vues par post de son seul post, dans sa
    // carte et dans le classement ; ses vues dans la barre du compte et
    // parmi les meilleurs posts (SV-425), et parmi ceux qui démarrent
    // (SV-459).
    assert_eq!(count(&harness, "1\u{a0}500"), 6);
    assert_eq!(count(&harness, "4\u{a0}000"), 0);
    assert!(harness.query_by_label("Sur 7 jours").is_some());
    Ok(())
}

#[test]
fn a_refused_key_is_said_in_the_page() -> TestResult {
    let fake = Fake::new(|_, _| Err(BufferError::KeyRefused));
    let (mut harness, _runtime) = opened(&["cle"], fake)?;
    settle(&mut harness);
    assert!(
        harness
            .query_by_label("clé 1 : clé refusée par Buffer")
            .is_some()
    );
    Ok(())
}

#[test]
fn an_unreachable_network_is_said_and_the_window_draws_while_it_waits() -> TestResult {
    let (fake, gate) = Fake::held(|_, _| Err(BufferError::Unreachable("délai dépassé".into())));
    let (mut harness, _runtime) = opened(&["cle"], fake)?;
    // Buffer ne répond pas : la fenêtre dessine, change d'onglet, revient.
    for _ in 0..3 {
        harness.run();
    }
    assert!(harness.query_by_label(RUNNING).is_some());
    harness.get_by_label("Montage").click();
    harness.run();
    assert!(harness.query_by_label(super::EDITING).is_some());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    gate.add_permits(1);
    settle(&mut harness);
    let said = "clé 1 : Buffer injoignable : délai dépassé";
    assert!(harness.query_by_label(said).is_some());
    Ok(())
}

#[test]
fn refresh_asks_buffer_again() -> TestResult {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let answer = world(&[("a", "tiktok")], &[]);
    let fake = Fake::new(move |key, body| {
        counted.fetch_add(1, Ordering::SeqCst);
        answer(key, body)
    });
    let (mut harness, _runtime) = opened(&["cle"], fake)?;
    settle(&mut harness);
    let once = calls.load(Ordering::SeqCst);
    assert!(once > 0);
    harness.get_by_label("Montage").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    harness.run();
    assert_eq!(harness.state().current(), Tab::Broadcast);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        once,
        "revenir sur l'onglet ne relève pas"
    );
    harness.get_by_label("Actualiser").click();
    // Le premier pas peut passer avant que la relève ne parte : attendre
    // qu'elle ait tout redemandé, puis qu'elle soit finie (SV-533).
    for _ in 0..500 {
        if calls.load(Ordering::SeqCst) >= 2 * once {
            break;
        }
        harness.run();
        thread::sleep(Duration::from_millis(10));
    }
    settle(&mut harness);
    assert_eq!(calls.load(Ordering::SeqCst), 2 * once);
    Ok(())
}

#[test]
fn without_a_key_every_view_leads_to_connections_in_one_click() -> TestResult {
    let (mut harness, _runtime) = opened(&[], two_accounts())?;
    for view in ["Vue d'ensemble", "Publier", "File d'attente"] {
        harness.get_by_label(view).click();
        harness.run();
        assert!(
            harness.query_by_label("Aucune clé Buffer").is_some(),
            "{view}"
        );
        assert!(harness.query_by_label("Ajouter la clé").is_none(), "{view}");
    }
    harness.get_by_label("Ouvrir Connexions").click();
    harness.run();
    assert!(harness.query_by_label("Ajouter la clé").is_some());
    Ok(())
}
