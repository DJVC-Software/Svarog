//! Le panneau qu'une extension déclare, mené au clic (SV-498) : son
//! onglet demande les blocs, les dessine, et un bouton appelle l'outil de
//! l'extension puis redemande les blocs.

use std::error::Error as StdError;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use tokio::runtime::Runtime;

use super::super::{Lab, page};
use super::blank;
use crate::client::tests::stub::Answers;
use crate::extension::tests::drawing::{PANEL, plans};
use crate::extension::tests::memory::{Launches, Mounted, PATIENCE};
use crate::extension::{BOUNDS, Here, Status};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'onglet de l'extension `plans`, prête.
fn shown() -> Result<(Harness<'static, Lab>, Launches, Runtime), Box<dyn StdError>> {
    let mounted = Mounted::with(Answers::Seeing(plans), BOUNDS, (PANEL, "plans"))?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches,
        runtime,
    } = mounted;
    let harness = Harness::new_ui_state(
        |ui, lab: &mut Lab| blank(|looking| page::tab(ui, lab, 0, (&Here::default(), looking))),
        Lab::new(bench),
    );
    Ok((harness, launches, runtime))
}

fn until(harness: &mut Harness<'_, Lab>, label: &str) -> TestResult {
    let deadline = Instant::now() + PATIENCE;
    while harness.query_by_label_contains(label).is_none() {
        if Instant::now() > deadline {
            return Err(format!("« {label} » attendu en vain").into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    Ok(())
}

/// Les outils appelés, dans l'ordre.
fn called(launches: &Launches) -> Vec<String> {
    launches
        .asked(0)
        .into_iter()
        .filter(|(method, _)| method == "tools/call")
        .filter_map(|(_, params)| params["name"].as_str().map(str::to_owned))
        .collect()
}

/// LE CRITÈRE : l'onglet demande ses blocs en s'ouvrant et les dessine ;
/// un bouton appelle l'outil de l'extension, puis les blocs sont
/// redemandés et disent ce qui a changé.
///
/// Les mutations qu'il tue : un panneau qui attend Actualiser pour se
/// remplir ; un bouton qui n'appelle rien, ou dont le panneau ne suit pas.
#[test]
fn the_tab_draws_its_blocks_and_a_button_calls_the_tool_then_redraws() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    until(&mut harness, "0 appel(s)")?;
    assert!(harness.query_by_label("Plans").is_some());
    harness.get_by_label("Compter").click();
    until(&mut harness, "1 appel(s)")?;
    assert_eq!(called(&launches), ["panel_render", "bump", "panel_render"]);
    Ok(())
}

/// LE CRITÈRE : un bouton vers un outil que l'extension ne publie pas est
/// grisé ; Actualiser redemande les blocs.
#[test]
fn a_button_to_an_unknown_tool_is_greyed_and_refresh_asks_again() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    until(&mut harness, "0 appel(s)")?;
    assert!(
        harness
            .get_by_label("Absent")
            .accesskit_node()
            .is_disabled()
    );
    harness.get_by_label(page::REFRESH).click();
    let deadline = Instant::now() + PATIENCE;
    while called(&launches).len() < 2 {
        if Instant::now() > deadline {
            return Err("Actualiser n'a rien redemandé".into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    assert_eq!(called(&launches), ["panel_render", "panel_render"]);
    Ok(())
}

/// LE CRITÈRE : placé en carte, le panneau se dessine dans l'onglet
/// Extensions, au-dessus des formulaires ; l'outil des blocs n'y a pas de
/// formulaire, celui de l'extension si.
#[test]
fn a_card_panel_is_drawn_in_the_extensions_tab_without_a_render_form() -> TestResult {
    let manifest = PANEL.replace("place = \"tab\"", "place = \"card\"");
    let mounted = Mounted::with(Answers::Seeing(plans), BOUNDS, (&manifest, "plans"))?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches: _launches,
        runtime: _runtime,
    } = mounted;
    let mut harness = Harness::new_ui_state(
        |ui, lab: &mut Lab| {
            blank(|looking| super::super::panel::show(ui, lab, (&Here::default(), looking)));
        },
        Lab::new(bench),
    );
    until(&mut harness, "0 appel(s)")?;
    assert!(harness.query_by_label(crate::extension::RENDER).is_none());
    // Le bouton des blocs, puis le formulaire de l'outil.
    assert_eq!(harness.query_all_by_label_contains("Compter").count(), 2);
    Ok(())
}
