//! L'onglet Extensions mené au clic, sur une extension en mémoire
//! (`extension/tests/memory.rs`), et le formulaire tiré d'un schéma.

use std::error::Error as StdError;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Map, Value, json};
use tokio::runtime::Runtime;

use super::Lab;
use super::form::{self, Values};
use super::frames::Looking;
use super::panel::{self, RUN, STOP};
use crate::album::Album;
use crate::client::tests::stub::Reply;
use crate::extension::BOUNDS;
use crate::extension::tests::memory::{Launches, Mounted, PATIENCE};
use crate::extension::{Here, Status};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'extension : `marker`, qui répond, au formulaire d'un texte et d'une
/// couleur ; `slow`, qui ne répond jamais.
fn script(method: &str, params: &Value) -> Reply {
    let schema = json!({ "type": "object", "properties": {
        "label": { "type": "string", "title": "Nom", "default": "Repère" },
        "color": { "enum": ["red", "blue"], "default": "red" },
        "svarog": { "type": "object" },
    }});
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [
            { "name": "marker", "title": "Poser un marqueur", "inputSchema": schema },
            { "name": "slow", "title": "Attendre", "inputSchema": { "type": "object" } },
        ]})),
        ("tools/call", Some("marker")) => Reply::Result(json!({
            "content": [{ "type": "text", "text": "marqueur posé" }],
        })),
        _ => Reply::Silent,
    }
}

/// L'onglet sur l'extension prête, à la tête de lecture 5/2, `clip-7`
/// choisi ; ce que ses lancements laissent.
fn shown() -> Result<(Harness<'static, Lab>, Launches, Runtime), Box<dyn StdError>> {
    let mounted = Mounted::new(script, BOUNDS)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches,
        runtime,
    } = mounted;
    let here = Here {
        playhead: "5/2".into(),
        selection: vec!["clip-7".into()],
    };
    let harness = Harness::new_ui_state(
        move |ui, lab: &mut Lab| blank(|looking| panel::show(ui, lab, (&here, looking))),
        Lab::new(bench),
    );
    Ok((harness, launches, runtime))
}

/// Dessine jusqu'à ce que `label` paraisse.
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

/// LE CRITÈRE : l'onglet montre l'outil et son formulaire ; Lancer
/// l'appelle avec les champs et l'objet `svarog`, et la réponse s'affiche.
#[test]
fn running_a_tool_sends_its_form_with_the_svarog_object_and_shows_the_answer() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    harness.run();
    assert!(harness.query_by_label("Nom").is_some());
    harness
        .query_all_by_label(RUN)
        .next()
        .ok_or("pas de Lancer")?
        .click();
    until(&mut harness, "marqueur posé")?;
    let asked = launches.asked(0);
    let (_, params) = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun appel")?;
    let arguments = &params["arguments"];
    assert_eq!(arguments["label"], "Repère");
    assert_eq!(arguments["color"], "red");
    assert_eq!(arguments["svarog"]["playhead"], "5/2");
    assert_eq!(arguments["svarog"]["selection"], json!(["clip-7"]));
    Ok(())
}

/// La réponse dit son outil par son titre : son nom d'appel ne se lit pas
/// (« `multicam_cut` » sous la réponse, vu à la capture, SV-546).
/// Mutation : `last` qui écrit le nom d'appel fait échouer ce test.
#[test]
fn the_last_answer_names_its_tool_by_its_title() -> TestResult {
    let (mut harness, _launches, _runtime) = shown()?;
    harness.run();
    harness
        .query_all_by_label(RUN)
        .next()
        .ok_or("pas de Lancer")?
        .click();
    until(&mut harness, "marqueur posé")?;
    assert!(harness.query_by_label("marker").is_none());
    Ok(())
}

/// LE CRITÈRE : pendant un appel, l'onglet le dit et offre Arrêter, qui
/// l'arrête.
#[test]
fn a_running_call_is_shown_and_stopped_from_the_tab() -> TestResult {
    let (mut harness, _launches, _runtime) = shown()?;
    harness.run();
    harness
        .query_all_by_label(RUN)
        .nth(1)
        .ok_or("pas de second Lancer")?
        .click();
    until(&mut harness, "En cours : Attendre")?;
    harness.get_by_label(STOP).click();
    until(&mut harness, "Arrêté.")?;
    Ok(())
}

/// `draw` avec ce que voit une fenêtre sans projet lu : un album vide, la
/// tête de lecture à zéro.
pub(super) fn blank<T>(draw: impl FnOnce(&Looking<'_>) -> T) -> T {
    let album = Album::new(None);
    draw(&Looking {
        album: &album,
        scene: None,
        playhead: Timecode::ZERO,
    })
}

fn schema() -> Map<String, Value> {
    let schema = json!({
        "type": "object",
        "required": ["count"],
        "properties": {
            "count": { "type": "integer" },
            "ratio": { "anyOf": [{ "type": "number" }, { "type": "null" }] },
            "svarog": { "type": "object" },
        },
    });
    schema.as_object().cloned().unwrap_or_default()
}

/// LE CRITÈRE : le formulaire ne montre pas l'objet `svarog`, et lit
/// chaque champ dans son type, une option comprise.
#[test]
fn the_form_reads_typed_fields_and_leaves_svarog_to_the_window() -> TestResult {
    let fields = form::fields(&schema(), &[]);
    let values: Values = [("count".into(), "3".into()), ("ratio".into(), "0.5".into())].into();
    let arguments = form::arguments(&fields, &values)?;
    assert_eq!(
        Value::Object(arguments),
        json!({ "count": 3, "ratio": 0.5 })
    );
    assert_eq!(form::initial(&fields).len(), 2);
    Ok(())
}

/// LE CRITÈRE : un champ requis laissé vide, ou illisible, empêche
/// l'appel en le nommant ; un champ facultatif vide n'est pas envoyé.
#[test]
fn a_missing_or_unreadable_field_is_named_and_an_empty_option_is_left_out() {
    let fields = form::fields(&schema(), &[]);
    let empty = form::initial(&fields);
    assert_eq!(
        form::arguments(&fields, &empty),
        Err("« count » est requis".into())
    );
    let wrong: Values = [("count".into(), "trois".into())].into();
    let told = form::arguments(&fields, &wrong);
    assert_eq!(told, Err("« count » : valeur illisible".into()));
    let bare: Values = [("count".into(), "3".into())].into();
    assert_eq!(
        form::arguments(&fields, &bare).ok().map(|a| a.len()),
        Some(1)
    );
}

mod frames;
mod ordered;
mod pages;
