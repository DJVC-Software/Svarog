//! Les onglets dans un harnais `egui_kittest` : la page de Montage est une
//! étiquette, et ce qui se montre se lit dans l'arbre d'accessibilité.

mod accounts;
mod analysis;
mod analytics;
mod broadcast;
mod charts;
mod connectors;
// Le faux sélecteur est un script `sh` rendu exécutable.
#[cfg(unix)]
mod curves;
mod exports;
mod foresight;
mod linked;
mod memo;
mod networks;
mod regime;
mod replugging;
mod services;
mod snapping;
mod tagging;
mod windows;

use std::sync::Arc;

use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use tokio::runtime::Runtime;

use super::{Accounts, Analytics, Converter, Pages, Stash, Tab, Tabs, TabsConfig};
use crate::buffer::tests::Fake;
use crate::buffer::{BufferKeys, Graphql, Relay};
use crate::client::Wake;
use crate::publish::tests::{FakeSite, site};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Ce que la page de Montage de l'épreuve montre.
pub(super) const EDITING: &str = "écran de montage";

/// L'heure du poste des épreuves, en secondes depuis l'époque Unix.
pub(super) const NOW: i64 = 1_800_000_000;

/// Une fenêtre que personne ne réveille : le harnais dessine quand
/// l'épreuve le lui dit.
pub(super) struct Nobody;

impl Wake for Nobody {
    fn wake(&self) {}
}

/// Le runtime des relèves de l'épreuve, à garder en vie autant qu'elle.
pub(super) fn runtime() -> std::io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
}

/// Les onglets que `config` range, sur `keys`, dont `graphql` répond aux
/// appels à Buffer et le faux site aux dépôts, réglé.
pub(super) fn tabs(
    config: TabsConfig,
    runtime: &Runtime,
    keys: BufferKeys,
    graphql: impl Graphql,
) -> Tabs {
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(graphql),
        Arc::new(Nobody),
        || NOW,
    );
    Tabs::new(config, pages(relay, keys, Box::new(memo::Jar::default())))
}

/// Les pages sur `keys`, dont `relay` fait partir les appels, et que
/// `stash` garde d'une ouverture à l'autre.
pub(super) fn pages(relay: Relay, keys: BufferKeys, stash: Box<dyn Stash>) -> Pages {
    Pages {
        accounts: Accounts::new(relay.clone(), Arc::new(FakeSite), site()),
        analytics: Analytics::new(keys, relay),
        converter: Converter::default(),
        extensions: crate::extension::Catalog::new(
            "/nulle-part/extensions".into(),
            crate::extension::Trust::default(),
        ),
        stash,
        places: crate::insight::Places::default(),
    }
}

/// Les onglets que `config` range, sans clé Buffer.
fn shown(config: TabsConfig) -> std::io::Result<(Harness<'static, Tabs>, Runtime)> {
    let runtime = runtime()?;
    let fake = Fake::new(|_, _| Ok(serde_json::Value::Null));
    let tabs = tabs(config, &runtime, BufferKeys::default(), fake);
    Ok((harness(tabs), runtime))
}

/// `tabs` dans un harnais, la page de Montage pour une étiquette.
pub(super) fn harness(tabs: Tabs) -> Harness<'static, Tabs> {
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label(EDITING));
            None
        });
    };
    let mut harness = Harness::builder()
        .with_size(vec2(1_200.0, 760.0))
        .build_ui_state(show, tabs);
    harness.run();
    harness
}

/// Le nombre de widgets que `label` nomme.
pub(super) fn count(harness: &Harness<'_, Tabs>, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

#[test]
fn the_window_opens_on_editing_with_the_four_tabs_in_the_rail() -> TestResult {
    let (harness, _runtime) = shown(TabsConfig::default())?;
    assert_eq!(harness.state().current(), Tab::Editing);
    assert!(harness.query_by_label(EDITING).is_some());
    for name in ["Montage", "Diffusion", "Convertisseur", "Réglages"] {
        assert_eq!(count(&harness, name), 1, "{name}");
    }
    for name in ["Comptes", "Analytique"] {
        assert_eq!(count(&harness, name), 0, "{name} est dans Diffusion");
    }
    Ok(())
}

#[test]
fn a_click_in_the_rail_shows_that_page_instead_of_editing() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    assert_eq!(harness.state().current(), Tab::Broadcast);
    assert!(harness.query_by_label(EDITING).is_none());
    harness.get_by_label("Montage").click();
    harness.run();
    assert!(harness.query_by_label(EDITING).is_some());
    Ok(())
}

#[test]
fn ctrl_and_a_rank_picks_the_tab_at_that_rank_of_the_rail() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::read(br#"{"order":["converter","editing"]}"#))?;
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    harness.run();
    assert_eq!(harness.state().current(), Tab::Converter);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num4);
    harness.run();
    assert_eq!(harness.state().current(), Tab::Settings);
    Ok(())
}

#[test]
fn a_tab_hidden_in_settings_leaves_the_rail_and_the_change_is_given_once() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    harness.get_by_label("Réglages").click();
    harness.run();
    assert!(harness.state_mut().take_changed().is_none());
    // Sur la page Réglages, chaque onglet est nommé deux fois : dans la
    // barre, et par sa case.
    assert_eq!(count(&harness, "Convertisseur"), 2);
    let case = harness
        .query_all_by_label("Convertisseur")
        .last()
        .ok_or("la case de Convertisseur manque")?;
    case.click();
    harness.run();
    assert_eq!(count(&harness, "Convertisseur"), 1, "plus dans la barre");
    let changed = harness.state_mut().take_changed().cloned();
    assert_eq!(
        changed.map(|config| config.shown()),
        Some(vec![Tab::Editing, Tab::Broadcast, Tab::Settings])
    );
    assert!(harness.state_mut().take_changed().is_none());
    Ok(())
}

#[test]
fn editing_and_settings_never_hide_and_unknown_tabs_are_forgotten() {
    let config = TabsConfig::read(br#"{"order":["settings","demain","settings"],"hidden":["editing","settings","analytics","analytics"]}"#);
    assert_eq!(
        config.shown(),
        vec![Tab::Settings, Tab::Editing, Tab::Broadcast, Tab::Converter]
    );
}

#[test]
fn a_file_written_before_the_converter_tab_gains_it_at_the_end() {
    let old = br#"{"order":["settings","broadcast","editing"],"hidden":[]}"#;
    assert_eq!(
        TabsConfig::read(old).shown(),
        vec![Tab::Settings, Tab::Broadcast, Tab::Editing, Tab::Converter]
    );
}

#[test]
fn accounts_and_analytics_read_back_as_broadcast_at_the_rank_of_the_first() -> TestResult {
    let old = br#"{"order":["converter","analytics","editing","accounts","settings"],"hidden":[]}"#;
    let config = TabsConfig::read(old);
    assert_eq!(
        config.shown(),
        vec![Tab::Converter, Tab::Broadcast, Tab::Editing, Tab::Settings]
    );
    let written = String::from_utf8(config.write()?)?;
    assert!(written.contains("\"broadcast\""));
    assert!(!written.contains("accounts") && !written.contains("analytics"));
    Ok(())
}

#[test]
fn broadcast_is_hidden_only_if_accounts_and_analytics_both_were() {
    let order = r#""order":["editing","accounts","analytics","converter","settings"]"#;
    let read = |hidden: &str| TabsConfig::read(format!("{{{order},{hidden}}}").as_bytes());
    let one = read(r#""hidden":["accounts"]"#);
    assert!(one.shown().contains(&Tab::Broadcast));
    let both = read(r#""hidden":["analytics","converter","accounts"]"#);
    assert_eq!(both.shown(), vec![Tab::Editing, Tab::Settings]);
}

#[test]
fn an_unreadable_file_gives_the_default_order() {
    assert_eq!(TabsConfig::read(b"pas du json"), TabsConfig::default());
    assert_eq!(TabsConfig::read(b"[]"), TabsConfig::default());
}

#[test]
fn moving_a_tab_down_swaps_it_with_the_next_and_the_last_stays() {
    let mut config = TabsConfig::default();
    config.swap_down(0);
    assert_eq!(
        config.shown(),
        vec![Tab::Broadcast, Tab::Editing, Tab::Converter, Tab::Settings]
    );
    config.swap_down(3);
    assert_eq!(config.shown()[3], Tab::Settings);
}
