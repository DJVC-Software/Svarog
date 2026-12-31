//! La carte Couverture du panneau d'export (SV-488) : cochée, elle montre
//! l'instant, le titre, le modèle et l'aperçu ; la couverture part avec le
//! lancement, à la tête de lecture tant que l'instant n'est pas tapé, et
//! son fichier se montre au rendu fini. Un instant illisible ne lance
//! rien.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::export::{calls, click, file, opened, ticked};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::outcome;
use crate::client::tests::exporting::{RENDER, done, exporting, page};
use crate::client::tests::stub::Reply;

/// La couverture que le bouchon dit écrire.
const COVER: &str = "/tmp/Rendus/export.cover.png";

/// L'export de l'épreuve, qui nomme sa couverture au lancement et finit
/// au premier suivi.
fn covering(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        (_, Some("render_start")) => {
            let cover = json!({ "output": COVER, "at": "0/1", "width": 1920, "height": 1080 });
            outcome(&json!({ "render_id": RENDER, "cover": cover }), false)
        }
        (_, Some("render_status")) => page(&done()),
        _ => exporting(method, params),
    }
}

/// `text` tapé dans le champ `label` de la carte.
fn typed(shown: &mut Shown, label: &str, text: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    shown.harness.step();
}

/// La carte ouverte : le panneau sur le fichier de l'épreuve, la case
/// cochée.
fn ticked_card(shown: &mut Shown) -> TestResult {
    opened(shown, file().to_str().ok_or("chemin hors UTF-8")?)?;
    shown
        .harness
        .get_by_role_and_label(Role::CheckBox, "Couverture")
        .click();
    shown.harness.step();
    Ok(())
}

/// La mutation qu'elle tue, dans `window/export/cover.rs` : la couverture
/// jamais mise dans l'ordre de rendu.
#[test]
fn the_cover_leaves_with_the_launch_at_the_playhead_and_its_file_is_shown() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, covering)?;
    ticked_card(&mut shown)?;
    assert!(
        shown.shows("Aperçu de la couverture"),
        "{:?}",
        shown.harness.root()
    );
    typed(&mut shown, "Titre", "Trois astuces");
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| shown.shows("export.cover.png"))?;
    let cover = json!({ "at": "0/1", "title": "Trois astuces", "preset": "badge" });
    let order = json!({ "output": file().to_str(), "preset": "brouillon", "cover": cover });
    assert_eq!(calls(&shown, "render_start"), [order]);
    Ok(())
}

#[test]
fn an_unreadable_instant_is_said_and_launches_nothing() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, covering)?;
    ticked_card(&mut shown)?;
    typed(&mut shown, "Instant (s)", "demain");
    let said = "Instant illisible : écris des secondes, 1,5 par exemple.";
    assert!(shown.shows(said), "{:?}", shown.harness.root());
    click(&mut shown, "Lancer");
    assert!(calls(&shown, "render_start").is_empty());
    Ok(())
}

#[test]
fn a_typed_instant_replaces_the_playhead() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, covering)?;
    ticked_card(&mut shown)?;
    typed(&mut shown, "Instant (s)", "1,5");
    click(&mut shown, "Lancer");
    ticked(&mut shown, |shown| !calls(shown, "render_start").is_empty())?;
    let sent = calls(&shown, "render_start");
    assert_eq!(sent[0]["cover"], json!({ "at": "3/2" }));
    Ok(())
}
