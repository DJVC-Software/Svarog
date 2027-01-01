//! Un geste fait pendant une relecture de suivi (SV-531) : les contrôles
//! restent allumés, et le geste part derrière la relecture au lieu de se
//! perdre.
//!
//! Le bouchon retient la réponse du `media_list` de la première relecture
//! d'après l'attache ([`SLOW`]) : tant qu'aucune requête ne le suit dans
//! son journal, la relecture est en vol, puisque le client n'envoie rien
//! avant sa réponse. Ce qui suit se joue donc pendant ce vol, à coup sûr,
//! et l'épreuve le vérifie après le clic au lieu de le supposer.

use std::time::{Duration, Instant};

use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::extending::chosen_in;
use super::recipes::{graphes, running};
use super::{Shown, TestResult};
use crate::client::tests::bench::PATIENCE;
use crate::client::tests::stub::Reply;

/// Ce que la relecture retenue attend sa réponse : bien plus qu'une image
/// du harnais sous charge, et moins que le délai de l'attache au banc, que
/// la relecture entière doit tenir.
const SLOW: Duration = Duration::from_secs(2);

/// Le bouton de la carte « Généré par … ».
const CANCEL: &str = "Annuler la génération";

/// [`running`], la réponse du deuxième `media_list` retenue [`SLOW`] : le
/// premier est celui de l'attache, le deuxième celui de la première
/// relecture de suivi. Rien n'est retenu après un `media_import`.
fn slow_follow(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    let reply = running(method, params);
    let named = |name: &str| seen.iter().filter(|(_, sent)| sent["name"] == name).count();
    let follow = params["name"] == "media_list" && named("media_list") == 1;
    if follow && named("media_import") == 0 {
        Reply::Late(SLOW, Box::new(reply))
    } else {
        reply
    }
}

/// Le nom de l'outil de chaque requête que le bouchon a reçue.
fn names(shown: &Shown) -> Vec<String> {
    let record = shown.stub.record();
    let name = |(_, params): &(String, Value)| params["name"].as_str().unwrap_or("").to_owned();
    record.requests.iter().map(name).collect()
}

/// Vrai tant que la relecture retenue attend sa réponse : son
/// `media_list` est la dernière requête reçue.
fn held(shown: &Shown) -> bool {
    let sent = names(shown);
    sent.iter().filter(|name| *name == "media_list").count() == 2
        && sent.last().is_some_and(|name| name == "media_list")
}

/// Une image toutes les cinq millisecondes, jusqu'à ce que la relecture
/// retenue soit en vol.
fn until_held(shown: &mut Shown) -> TestResult {
    let deadline = Instant::now() + PATIENCE;
    while !held(shown) {
        if Instant::now() > deadline {
            return Err(format!("aucune relecture de suivi : {:?}", names(shown)).into());
        }
        shown.harness.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// LE CRITÈRE : pendant une relecture de suivi, « Annuler la génération »
/// reste allumé, et le clic part en `media_import` une fois la relecture
/// répondue.
///
/// Les mutations qu'elle tue : dans `window/panes.rs`, l'inspecteur éteint
/// par la relecture de suivi ; dans `domain/desk.rs`, le geste refusé
/// tant qu'elle vole.
#[test]
fn a_click_during_a_follow_reread_is_sent_after_it() -> TestResult {
    let shown = Shown::wide_seeing(slow_follow)?;
    let mut shown = chosen_in(shown, graphes()?, ("V1", 180.0))?;
    until_held(&mut shown)?;
    shown.harness.step();
    let button = shown.harness.get_by_label(CANCEL);
    assert!(
        !button.accesskit_node().is_disabled(),
        "« {CANCEL} » éteint pendant la relecture de suivi"
    );
    button.click();
    shown.harness.step();
    assert!(held(&shown), "la relecture a répondu avant le clic");
    assert!(shown.writing(), "le clic tombé pendant la relecture perdu");
    shown.until_answered()?;
    let imports: Vec<Value> = {
        let record = shown.stub.record();
        let import = |(_, params): &&(String, Value)| params["name"] == "media_import";
        let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
        record
            .requests
            .iter()
            .filter(import)
            .map(arguments)
            .collect()
    };
    let cancel = json!({ "recipe": { "media_id": "1", "cancel": true } });
    assert_eq!(imports, [cancel]);
    Ok(())
}
