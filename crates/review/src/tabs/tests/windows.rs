//! Les onglets dans leurs fenêtres (SV-456) : le clic droit d'un onglet de
//! la barre, son glissé hors d'elle, « Tout rattacher », et ce que la
//! principale montre pendant ce temps. `egui_kittest` dessine les
//! fenêtres détachées en fenêtres flottantes dans la principale, par le
//! même code : leur titre et leur page s'y lisent.

use egui::pos2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{EDITING, count, shown};
use crate::split::Pane;
use crate::tabs::{Tab, Tabs, TabsConfig};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Le nœud de la barre qui porte `name` : le plus à gauche.
fn rail<'h>(harness: &'h Harness<'static, Tabs>, name: &'h str) -> egui_kittest::Node<'h> {
    let nodes = harness.query_all_by_label(name);
    let left = nodes.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    left.unwrap_or_else(|| harness.get_by_label(name))
}

/// Le clic droit de l'onglet `name`, puis l'entrée `entry`.
fn from_menu(harness: &mut Harness<'static, Tabs>, name: &str, entry: &str) {
    let cell = rail(harness, name).rect().center();
    harness.hover_at(cell);
    harness.run_steps(2);
    rail(harness, name).click_secondary();
    harness.run_steps(3);
    harness.get_by_label(entry).click();
    harness.run_steps(3);
}

/// Ce qui a sa fenêtre.
fn detached(harness: &Harness<'static, Tabs>) -> Vec<Pane> {
    let layout = harness.state().config.layout();
    layout
        .windows()
        .iter()
        .map(|placement| placement.pane)
        .collect()
}

/// La mutation qu'elle tue, dans `tabs/rail.rs` : une entrée qui ne
/// détache rien, ou un réglage changé qui ne s'écrit pas.
#[test]
fn the_right_click_opens_a_tab_in_its_own_window_and_the_change_is_written() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    from_menu(&mut harness, "Diffusion", "Ouvrir dans une fenêtre");
    assert_eq!(detached(&harness), vec![Pane::Broadcast]);
    assert!(harness.query_by_label("Svarog — Diffusion").is_some());
    // La principale garde le montage sous les yeux.
    assert_eq!(count(&harness, EDITING), 1);
    let written = harness.state_mut().take_changed().cloned();
    let reread = TabsConfig::read(&written.ok_or("rien à écrire")?.write()?);
    assert_eq!(reread.layout(), harness.state().config.layout());
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/windows.rs` : la principale qui
/// montre encore la page partie, ou plus rien.
#[test]
fn detaching_the_tab_in_view_shows_the_next_one_left_at_home() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    from_menu(&mut harness, "Montage", "Ouvrir dans une fenêtre");
    assert!(harness.query_by_label("Svarog — Montage").is_some());
    // Le montage, une seule fois : dans sa fenêtre.
    assert_eq!(count(&harness, EDITING), 1);
    assert_eq!(harness.state().at_home(), Some(Tab::Broadcast));
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/windows.rs` : une fenêtre rattachée
/// qui reste ouverte, ou un onglet regardé qui change.
#[test]
fn attaching_everything_closes_the_windows_without_changing_the_tab_in_view() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    from_menu(&mut harness, "Convertisseur", "Ouvrir dans une fenêtre");
    from_menu(&mut harness, "Réglages", "Ouvrir dans une fenêtre");
    assert_eq!(detached(&harness), vec![Pane::Converter, Pane::Settings]);
    from_menu(&mut harness, "Montage", "Tout rattacher");
    assert!(detached(&harness).is_empty());
    assert!(harness.query_by_label("Svarog — Réglages").is_none());
    assert_eq!(harness.state().current(), Tab::Editing);
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/unhook.rs` : un glissé lâché près
/// de la barre qui détache, ou lâché loin qui ne détache pas.
#[test]
fn a_tab_dragged_out_of_the_rail_opens_in_its_window() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    let from = rail(&harness, "Convertisseur").rect().center();
    for (to, expected) in [
        (pos2(90.0, from.y), vec![]),
        (pos2(600.0, 300.0), vec![Pane::Converter]),
    ] {
        harness.hover_at(from);
        harness.drag_at(from);
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.drop_at(to);
        harness.run_steps(3);
        assert_eq!(detached(&harness), expected, "lâché en {to:?}");
    }
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/windows.rs` : une principale vide
/// quand chaque page est partie.
#[test]
fn with_every_page_away_the_main_window_says_so_and_attaches_them_back() -> TestResult {
    // Petites : flottantes dans la principale, elles ne couvrent pas le
    // bouton qu'on y cherche.
    let file = br#"{"order":[],"windows":[{"pane":"editing","size":[240,160]},
        {"pane":"broadcast","size":[240,160]},{"pane":"converter","size":[240,160]},
        {"pane":"settings","size":[240,160]}]}"#;
    let (mut harness, _runtime) = shown(TabsConfig::read(file))?;
    assert_eq!(detached(&harness).len(), 4);
    assert!(
        harness
            .query_by_label("Chaque page est dans sa fenêtre")
            .is_some()
    );
    let buttons = harness.query_all_by_label("Tout rattacher");
    let main = buttons.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    main.ok_or("aucun bouton")?.click();
    harness.run_steps(3);
    assert!(detached(&harness).is_empty());
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/config.rs` : une disposition qui ne
/// se garde pas, ou qui se perd quand le reste du réglage est relu.
#[test]
fn the_layout_reads_back_from_the_file_with_the_rest_of_the_settings() -> TestResult {
    let file = br#"{"order":["settings","editing"],"hidden":["converter"],
        "windows":[{"pane":"broadcast","at":[1940,40],"size":[1280,800]},{"pane":"timeline"}]}"#;
    let config = TabsConfig::read(file);
    assert_eq!(
        config.shown(),
        vec![Tab::Settings, Tab::Editing, Tab::Broadcast]
    );
    let panes: Vec<Pane> = config.layout().windows().iter().map(|p| p.pane).collect();
    assert_eq!(panes, vec![Pane::Broadcast, Pane::Timeline]);
    assert_eq!(TabsConfig::read(&config.write()?), config);
    let (harness, _runtime) = shown(config)?;
    assert!(harness.query_by_label("Svarog — Diffusion").is_some());
    Ok(())
}

/// La mutation qu'elle tue, dans `tabs/config.rs` : les panneaux masqués
/// perdus au relancement, ou un fichier sans `masked` qui masquerait.
#[test]
fn the_masked_panels_read_back_and_a_file_without_them_shows_everything() -> TestResult {
    let file = br#"{"order":[],"windows":[],"masked":["inspector"]}"#;
    let config = TabsConfig::read(file);
    assert!(config.layout().masks(Pane::Inspector));
    assert_eq!(TabsConfig::read(&config.write()?), config);
    let old = TabsConfig::read(br#"{"order":[],"windows":[]}"#);
    assert!(!old.layout().masks(Pane::Inspector));
    assert!(!String::from_utf8(old.write()?)?.contains("masked"));
    Ok(())
}
