//! La case de fermeture pendant une écriture (SV-242) : la fenêtre ne part
//! pas au milieu de l'échange, qui manquerait au fichier ; elle part à sa
//! réponse.
//!
//! La demande de fermeture est l'événement qu'eframe pose quand la case
//! est cliquée (`ViewportEvent::Close`), et la réponse de la fenêtre se lit
//! dans les commandes de l'image : `CancelClose` la retient, `Close` la
//! renouvelle (`egui-winit` 0.36.2 la repose en événement à l'image
//! suivante, et eframe ferme si rien ne l'annule).

use egui::{FullOutput, ViewportCommand, ViewportEvent, ViewportId, vec2};

use super::mouse::{accepts, edits, on, press, release};
use super::{Mode, Shown, TestResult};

/// Les commandes que la dernière image a demandées à la fenêtre native.
fn commands(output: &FullOutput) -> Vec<ViewportCommand> {
    output
        .viewport_output
        .get(&ViewportId::ROOT)
        .map(|viewport| viewport.commands.clone())
        .unwrap_or_default()
}

/// La case de fermeture cliquée, lue à l'image suivante.
fn ask_close(shown: &mut Shown) {
    let viewports = &mut shown.harness.input_mut().viewports;
    let root = viewports.entry(ViewportId::ROOT).or_default();
    root.events.push(ViewportEvent::Close);
}

/// Le nom de chaque outil que le bouchon a reçu.
fn tools(shown: &Shown) -> Vec<String> {
    let record = shown.stub.record();
    let name =
        |(_, params): &(String, serde_json::Value)| params["name"].as_str().map(str::to_owned);
    record.requests.iter().filter_map(name).collect()
}

/// Plan3 tiré de 12 pixels et relâché, puis la case de fermeture cliquée
/// pendant que l'écriture est en vol : l'image annule la fermeture. Quand
/// la réponse arrive, la fenêtre la renouvelle, et l'échange est allé
/// jusqu'à `project_save` et `project_close`.
///
/// La mutation qu'elle tue, dans `window.rs` : la fermeture laissée
/// passer pendant l'écriture, que l'arrêt du runtime coupe ensuite au
/// milieu de l'échange.
#[test]
fn a_close_asked_during_a_write_waits_for_its_answer() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    ask_close(&mut shown);
    shown.harness.step();
    // Lu pendant l'écriture, sinon l'épreuve ne dit rien : la réponse
    // demande sept allers et retours de 20 ms au bouchon.
    assert!(shown.writing(), "la réponse est arrivée avant la fermeture");
    let held = commands(shown.harness.output());
    assert!(held.contains(&ViewportCommand::CancelClose), "{held:?}");
    assert!(!held.contains(&ViewportCommand::Close), "{held:?}");
    shown.until_answered()?;
    let renewed = commands(shown.harness.output());
    assert!(renewed.contains(&ViewportCommand::Close), "{renewed:?}");
    assert_eq!(edits(&shown).len(), 1);
    let exchange = tools(&shown);
    assert_eq!(exchange.last().map(String::as_str), Some("project_close"));
    assert!(
        exchange.iter().any(|tool| tool == "project_save"),
        "{exchange:?}"
    );
    Ok(())
}

/// Sans écriture en vol, la case de fermeture ferme : rien ne l'annule, et
/// la fenêtre n'en demande pas une seconde.
///
/// La mutation qu'elle tue, dans `window.rs` : toute fermeture annulée,
/// la fenêtre qui ne se ferme plus.
#[test]
fn a_close_asked_with_no_write_in_flight_is_let_through() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    ask_close(&mut shown);
    shown.harness.step();
    let sent = commands(shown.harness.output());
    assert!(!sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
    assert!(!sent.contains(&ViewportCommand::Close), "{sent:?}");
    Ok(())
}
