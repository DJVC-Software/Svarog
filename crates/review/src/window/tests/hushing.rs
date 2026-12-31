//! « Couper les silences » dans l'inspecteur (SV-429) : le clic demande
//! au serveur les silences de la source de la voix, au niveau choisi ;
//! « Appliquer » envoie un `extract` par coupe cochée.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : la voix (clip 9,
//! média 3) sur Voix en [1, 11) s, lue depuis zéro, soit [40, 440) pixels,
//! à 24 i/s. Le serveur bouchonné lui trouve un silence en [2, 3,5) s de
//! son média, et un en [6, 7,5) s.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};
use crate::client::tests::bench::{PATIENCE, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::Phase;

/// [`accepts`], et deux silences à toute recherche.
fn silent(method: &str, params: &Value) -> Reply {
    if params["name"] == "media_analyze" && params["arguments"]["op"] == "silences" {
        let found = json!({
            "media_id": "3",
            "starts": ["2/1", "6/1"], "starts_display": ["00:00:02.000", "00:00:06.000"],
            "ends": ["7/2", "15/2"], "ends_display": ["00:00:03.500", "00:00:07.500"],
        });
        return outcome(&found, false);
    }
    accepts(method, params)
}

/// Le bouton `label` de l'inspecteur, amené dans la vue, cliqué.
fn click(shown: &mut Shown, label: &str) -> TestResult {
    let target = shown.harness.query_all_by_label(label).last();
    target.ok_or(format!("pas de « {label} »"))?.scroll_to_me();
    shown.harness.run_steps(20);
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
    settled(shown)
}

/// Une image à chaque réponse, jusqu'à ce qu'aucun appel du bureau ne
/// soit en vol : la recherche n'est pas une écriture.
fn settled(shown: &mut Shown) -> TestResult {
    loop {
        shown.harness.step();
        let busy = shown.harness.state().as_ref().is_some_and(
            |window| matches!(window.review().phase(), Phase::Attached(desk) if desk.busy()),
        );
        if !busy {
            return Ok(());
        }
        shown
            .rings
            .recv_timeout(PATIENCE)
            .map_err(|_| "appel jamais répondu")?;
    }
}

/// La fenêtre large, la voix choisie, ses silences demandés.
fn hushed() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(silent)?;
    shown.until_shown("Voix")?;
    let voice = on(&shown, "Voix", 200.0)?;
    press(&mut shown, voice, &[]);
    release(&mut shown, voice);
    shown.harness.step();
    click(&mut shown, "Couper les silences")?;
    shown.harness.run_steps(3);
    Ok(shown)
}

/// La mutation qu'elle tue, dans `client/hush.rs` : la recherche sur tout
/// le média plutôt que sur la source du clip, ou sans le niveau choisi.
#[test]
fn the_search_asks_the_clip_source_at_the_chosen_level() -> TestResult {
    let shown = hushed()?;
    let asked: Vec<Value> = {
        let record = shown.stub.record();
        let analyze = |(_, params): &&(String, Value)| params["name"] == "media_analyze";
        let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
        let all = record.requests.iter().filter(analyze).map(arguments);
        all.filter(|arguments| arguments["op"] == "silences")
            .collect()
    };
    let range = json!({ "start": "0/1", "duration": "10/1" });
    let expected = json!({
        "op": "silences", "media_id": "3", "range": range,
        "threshold_db": -40, "min_duration": "3/10",
    });
    assert_eq!(asked, [expected]);
    Ok(())
}

/// Les silences [3, 4,5) et [7, 8,5) sur la piste, moins leurs marges,
/// sur des trames : [75/24, 105/24) et [171/24, 201/24). La seconde
/// décochée, seule la première part.
///
/// La mutation qu'elle tue, dans `window/inspector/hush.rs` : la case
/// décochée envoyée quand même.
#[test]
fn an_unticked_cut_stays_and_the_ticked_one_is_extracted() -> TestResult {
    let mut shown = hushed()?;
    let ticks: Vec<String> = shown
        .harness
        .query_all_by_role(Role::CheckBox)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label.ends_with("silence"))
        .collect();
    assert_eq!(ticks.len(), 2, "{ticks:?}");
    shown.harness.get_by_label(&ticks[1]).click();
    shown.harness.run_steps(2);
    click(&mut shown, "Appliquer")?;
    let range = json!({ "start": "25/8", "duration": "5/4" });
    assert_eq!(edits(&shown), [json!({ "op": "extract", "range": range })]);
    Ok(())
}

/// Les deux coupes cochées partent en un lot, la dernière d'abord.
#[test]
fn both_cuts_go_in_one_batch_from_the_last() -> TestResult {
    let mut shown = hushed()?;
    click(&mut shown, "Appliquer")?;
    let range = |start: &str, duration: &str| json!({ "start": start, "duration": duration });
    let ops = json!([
        { "op": "extract", "range": range("57/8", "5/4") },
        { "op": "extract", "range": range("25/8", "5/4") },
    ]);
    assert_eq!(edits(&shown), [json!({ "op": "batch", "ops": ops })]);
    Ok(())
}
