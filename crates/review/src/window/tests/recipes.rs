//! La carte « Généré par … » de l'inspecteur d'un clip, et « Nouveau média
//! généré… » (SV-513) : chaque réglage part en un seul `media_import
//! {recipe}`, jamais en `timeline_edit` ; la génération en cours dit sa
//! part et ce qui reste, et s'annule ; un échec dit sa cause.
//!
//! Les générateurs offerts sont ceux de l'exemple Graphes du dépôt
//! (`examples/extensions/graphes`), lus comme la fenêtre les lit. Le
//! projet est celui de la vidéo de test : sur V1, plan2 (clip 7, média 1)
//! sur [120, 240) pixels, dont le catalogue fait ici une courbe générée.

use std::error::Error as StdError;
use std::fs;

use egui::vec2;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::extending::chosen;
use super::framing::dial;
use super::menus::unfold;
use super::mouse::{accepts, edits, press, release};
use super::titles::retype;
use super::{Shown, TestResult};
use crate::client::tests::bench::PATIENCE;
use crate::client::tests::bench::{TEST_MEDIA, outcome};
use crate::client::tests::stub::Reply;
use crate::extension::{Offers, scan};

/// Le manifeste de l'exemple Graphes.
const GRAPHES: &str = include_str!("../../../../../examples/extensions/graphes/extension.toml");

/// Les générateurs de l'extension Graphes, lus d'un dossier comme la
/// fenêtre lit celui des données.
pub(super) fn graphes() -> Result<Offers, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-graphes-{}", std::process::id()));
    fs::create_dir_all(dir.join("graphes"))?;
    fs::write(dir.join("graphes").join("extension.toml"), GRAPHES)?;
    let offers = Offers::of(&scan(&dir));
    if offers.makers().is_empty() {
        return Err("l'exemple Graphes n'offre aucun générateur".into());
    }
    Ok(offers)
}

/// [`accepts`], `media_import` aussi, le média 1 du catalogue généré par
/// la courbe de Graphes dans l'état `state`.
fn serving(method: &str, params: &Value, state: &Value) -> Reply {
    match params["name"].as_str() {
        Some("media_import") => outcome(&json!({ "media_id": "1" }), false),
        Some("media_list") => {
            let Ok(mut page) = serde_json::from_str::<Value>(TEST_MEDIA) else {
                return Reply::Error;
            };
            let mut made = json!({
                "extension": "graphes", "generator": "courbe", "title": "Courbe animée",
                "output": "video_alpha", "duration": "6/1", "duration_display": "00:00:06.000",
                "values": { "title": "Loyers", "line_width": 6, "grid": true },
                "regenerable": true,
            });
            if let (Some(made), Some(state)) = (made.as_object_mut(), state.as_object()) {
                made.extend(state.clone());
            }
            page["media"][1]["generated"] = made;
            outcome(&page, false)
        }
        _ => accepts(method, params),
    }
}

/// Le média 1 prêt.
pub(super) fn ready(method: &str, params: &Value) -> Reply {
    serving(method, params, &json!({ "state": "ready" }))
}

/// Le média 1 aux deux cinquièmes de sa génération, en quatre secondes.
pub(super) fn running(method: &str, params: &Value) -> Reply {
    let state = json!({ "state": "generating", "progress": 0.4, "elapsed": 4.0 });
    serving(method, params, &state)
}

/// Le média 1 dont la génération a échoué.
fn failed(method: &str, params: &Value) -> Reply {
    let state = json!({ "state": "failed", "reason": "le générateur a rendu 1 : pycairo manque" });
    serving(method, params, &state)
}

/// Ce que `media_import` a reçu, dans l'ordre.
fn imports(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let import = |(_, params): &&(String, Value)| params["name"] == "media_import";
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(import)
        .map(arguments)
        .collect()
}

/// Attend que la fenêtre ait envoyé un `media_import` et reçu sa réponse.
///
/// `until_answered` seul ne suffit pas : sous charge, l'image qui suit le
/// clic peut n'avoir encore rien envoyé, et l'épreuve lisait un journal
/// vide (SV-523).
fn until_imported(shown: &mut Shown) -> TestResult {
    let deadline = std::time::Instant::now() + PATIENCE;
    while imports(shown).is_empty() {
        if std::time::Instant::now() > deadline {
            return Err("aucun media_import envoyé".into());
        }
        shown.harness.step();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    shown.until_answered()
}

/// Attend que le bouton `label` garde la même place deux images de suite.
///
/// Le clic vise le rectangle que l'arbre d'accessibilité a reçu à l'image
/// d'avant : si la carte se remet en page entre deux images, le clic tombe
/// à côté du bouton et se perd (SV-543).
fn steady(shown: &mut Shown, label: &str) -> TestResult {
    let deadline = std::time::Instant::now() + PATIENCE;
    let place = |shown: &Shown| shown.harness.get_by_label(label).rect();
    let mut last = place(shown);
    loop {
        shown.harness.step();
        let now = place(shown);
        if now == last {
            return Ok(());
        }
        if std::time::Instant::now() > deadline {
            return Err(format!("« {label} » bouge encore").into());
        }
        last = now;
    }
}

/// Vrai si un nœud porte `label` dans son nom.
fn told(shown: &Shown, label: &str) -> bool {
    shown
        .harness
        .query_all_by_label_contains(label)
        .next()
        .is_some()
}

/// [`accepts`], `media_import` aussi, sans média généré au catalogue.
fn plain(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("media_import") => outcome(&json!({ "media_id": "4" }), false),
        _ => accepts(method, params),
    }
}

/// LE CRITÈRE : la carte d'un clip généré porte le nom de l'extension, le
/// générateur, l'état, et un réglage par paramètre rangé sous son groupe.
///
/// La mutation qu'elle tue, dans `inspector/made.rs` : la carte jamais
/// montrée, ou ses groupes perdus.
#[test]
fn a_generated_clip_shows_its_recipe_grouped_as_the_manifest_says() -> TestResult {
    let shown = chosen(ready, graphes()?, ("V1", 180.0))?;
    for label in [
        "Généré par Graphes animés",
        "Courbe animée",
        "Prêt",
        "Textes",
        "Couleurs",
        "Style",
        "Couleur de la courbe",
        "Épaisseur",
        "Durée (s)",
    ] {
        assert!(told(&shown, label), "{label} manque");
    }
    Ok(())
}

/// Une unité tapée part en un seul `media_import {recipe}`, à Entrée, et
/// aucun `timeline_edit` : la recette est au média, pas au clip.
#[test]
fn a_typed_text_retunes_the_recipe_alone() -> TestResult {
    let mut shown = chosen(ready, graphes()?, ("V1", 180.0))?;
    retype(&mut shown, "Unité", "k€")?;
    let sent = json!({ "recipe": { "media_id": "1", "values": { "unit": "k€" } } });
    assert_eq!(imports(&shown), [sent]);
    assert!(edits(&shown).is_empty());
    Ok(())
}

/// Une épaisseur tapée part entière : le serveur range un entier sans
/// décimale, et la recette d'avant reviendrait du cache sinon.
#[test]
fn a_typed_number_is_sent_as_an_integer() -> TestResult {
    let mut shown = chosen(ready, graphes()?, ("V1", 180.0))?;
    retype(&mut shown, "Épaisseur", "12")?;
    let sent = json!({ "recipe": { "media_id": "1", "values": { "line_width": 12 } } });
    assert_eq!(imports(&shown), [sent]);
    Ok(())
}

/// Pendant la génération, la carte dit la part faite et ce qui reste, la
/// liste des médias le dit aussi, et « Annuler la génération » l'arrête.
///
/// La mutation qu'elle tue : l'estimation tirée du seul temps passé, ou
/// l'annulation envoyée comme un réglage.
#[test]
fn a_generation_in_flight_says_what_remains_and_cancels() -> TestResult {
    let mut shown = chosen(running, graphes()?, ("V1", 180.0))?;
    assert!(told(&shown, "Génération · 40 %"), "la part faite tue");
    assert!(told(&shown, "Environ 6 s restantes"), "le reste tu");
    assert!(told(&shown, "graphes · en cours 40 %"), "la liste muette");
    steady(&mut shown, "Annuler la génération")?;
    shown.harness.get_by_label("Annuler la génération").click();
    until_imported(&mut shown)?;
    let cancel = json!({ "recipe": { "media_id": "1", "cancel": true } });
    assert_eq!(imports(&shown), [cancel]);
    Ok(())
}

/// Un échec se dit avec sa cause, et le clip garde l'ancien fichier.
#[test]
fn a_failure_says_its_cause_and_keeps_the_former_file() -> TestResult {
    let shown = chosen(failed, graphes()?, ("V1", 180.0))?;
    assert!(told(
        &shown,
        "Échec : le générateur a rendu 1 : pycairo manque"
    ));
    assert!(told(&shown, "Le clip garde le fichier d'avant."));
    Ok(())
}

/// Sans l'extension, la carte se dit absente et ne montre aucun réglage.
#[test]
fn without_its_extension_the_recipe_is_shown_unavailable() -> TestResult {
    let shown = chosen(ready, Offers::default(), ("V1", 180.0))?;
    assert!(told(&shown, "Généré par graphes"));
    assert!(!told(&shown, "Épaisseur"), "un réglage sans manifeste");
    Ok(())
}

/// LE CRITÈRE : Fichier › Nouveau média généré… › Courbe animée pose une
/// recette de la courbe à ses valeurs par défaut.
#[test]
fn a_new_generated_medium_poses_a_default_recipe() -> TestResult {
    let mut shown = chosen(plain, graphes()?, ("V1", 180.0))?;
    unfold(&mut shown, "Fichier");
    shown
        .harness
        .get_by_label_contains("Nouveau média généré…")
        .hover();
    shown.harness.run_steps(3);
    shown.harness.get_by_label("Courbe animée").click();
    shown.harness.step();
    shown.until_answered()?;
    let pose = json!({ "recipe": { "extension": "graphes", "generator": "courbe" } });
    assert_eq!(imports(&shown), [pose]);
    Ok(())
}

/// LE CRITÈRE : glisser l'épaisseur n'envoie rien pendant le geste, puis
/// une seule recette au relâchement.
///
/// La mutation qu'elle tue, dans `inspector/control.rs` : une génération
/// lancée à chaque image du glissé.
#[test]
fn dragging_a_number_sends_one_recipe_on_release() -> TestResult {
    let mut shown = chosen(ready, graphes()?, ("V1", 180.0))?;
    let from = dial(&mut shown, "Épaisseur · curseur")?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert!(imports(&shown).is_empty(), "parti pendant le glissé");
    release(&mut shown, from + vec2(40.0, 0.0));
    shown.until_answered()?;
    let sent = imports(&shown);
    assert_eq!(sent.len(), 1, "{sent:?}");
    let width = &sent[0]["recipe"]["values"]["line_width"];
    assert!(width.as_i64().is_some_and(|width| width > 6), "{width}");
    Ok(())
}
