//! « Enregistrer l'image… » et « Copier les chapitres » (SV-448), du menu
//! Fichier et du clic droit sur le moniteur, contre le bouchon.
//!
//! Le bouchon sert le projet de test (11 s), auquel il ajoute deux
//! marqueurs nommés, à 0 et à 5 s, et un sans titre ; il répond à
//! `preview` avec `output` comme le serveur, sans rien écrire.

use egui::OutputCommand;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::window::monitor::{CHAPTERS, SAVE, SCREEN};

/// Le projet de test, marqué ; `preview` avec `output` aboutit.
fn marked(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") => match serde_json::from_str::<Value>(TEST_100) {
            Ok(mut page) => {
                page["markers"] = json!([
                    { "id": "1", "at": "0/1", "label": "Ouverture", "color": "red", "note": null },
                    { "id": "2", "at": "5/1", "label": "Le marché", "color": "red", "note": null },
                    { "id": "3", "at": "8/1", "label": "", "color": "red", "note": null },
                ]);
                outcome(&page, false)
            }
            Err(_) => Reply::Error,
        },
        Some("preview") if params["arguments"]["output"].is_string() => {
            let output = params["arguments"]["output"].clone();
            outcome(&json!({ "format": "png", "output": output }), false)
        }
        _ => like_main(method, params),
    }
}

/// La fenêtre large sur le projet marqué, une fois le moniteur montré.
fn opened() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(marked)?;
    shown.until_shown(SCREEN)?;
    Ok(shown)
}

/// Le texte que la dernière image a mis dans le presse-papiers.
fn copied(shown: &Shown) -> Option<String> {
    let commands = &shown.harness.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

/// Les `preview` avec `output` que le bouchon a reçus.
#[cfg(unix)]
fn saved(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let saving = |(_, params): &&(String, Value)| {
        params["name"] == "preview" && params["arguments"]["output"].is_string()
    };
    let requests = record.requests.iter().filter(saving);
    requests
        .map(|(_, params)| params["arguments"].clone())
        .collect()
}

/// LE CRITÈRE des chapitres : le menu Fichier copie une ligne par
/// marqueur nommé à partir de 00:00, et dit ce que `YouTube` refuserait —
/// deux chapitres, de 5 et de 6 s : le premier avertissement, et le
/// nombre des deux autres.
#[test]
fn the_file_menu_copies_the_chapters_and_says_what_youtube_would_refuse() -> TestResult {
    let mut shown = opened()?;
    shown.harness.get_by_label("Fichier").click();
    shown.harness.run_steps(2);
    shown.harness.get_by_label(CHAPTERS).click();
    shown.harness.step();
    assert_eq!(
        copied(&shown).as_deref(),
        Some("00:00 Ouverture\n00:05 Le marché")
    );
    shown.harness.step();
    assert!(shown.shows("2 chapitres copiés"));
    assert!(shown.shows("2 chapitres : YouTube en demande au moins 3 (+2)"));
    Ok(())
}

/// Le clic droit sur le moniteur offre les deux entrées.
#[test]
fn a_right_click_on_the_monitor_offers_the_image_and_the_chapters() -> TestResult {
    let mut shown = opened()?;
    assert!(!shown.shows(SAVE));
    shown.harness.get_by_label(SCREEN).click_secondary();
    shown.harness.run_steps(2);
    assert!(shown.shows(SAVE) && shown.shows(CHAPTERS));
    Ok(())
}

/// LE CRITÈRE de l'image : « Enregistrer l'image… » ouvre le sélecteur, et
/// le nom qu'il rend part en `preview` avec `output`, `.png` ajouté, à la
/// tête de lecture ; la barre dit où l'image est écrite.
#[cfg(unix)]
#[test]
fn saving_the_image_sends_the_chosen_name_as_a_png_output() -> TestResult {
    let mut shown = opened()?;
    let zenity = super::importing::fake_zenity("vignette")?;
    if let Some(window) = shown.harness.state_mut().as_mut() {
        window.save_with(zenity);
    }
    shown.harness.get_by_label(SCREEN).click_secondary();
    shown.harness.run_steps(2);
    shown.harness.get_by_label(SAVE).click();
    // Le choix du sélecteur ne réveille pas l'épreuve : il se guette.
    shown.polled(|shown| !saved(shown).is_empty())?;
    shown.until(|shown| shown.shows("Image enregistrée : vignette.png"))?;
    let chosen = std::env::temp_dir().join("vignette.png");
    let sent = json!({ "op": "frame", "at": "0/1", "output": chosen.to_string_lossy() });
    assert_eq!(saved(&shown), [sent]);
    Ok(())
}
