//! Le panneau « Contrôle » (SV-450), contre le bouchon : « Contrôler »
//! envoie `timeline_inspect` avec `checks` et les seuils réglés, les
//! alertes se lisent dans le panneau, un clic sur l'une mène la tête de
//! lecture et choisit ses clips, et la pastille d'« Exporter » les compte
//! sans fermer l'export.
//!
//! Le projet est celui de la vidéo de test : la voix, clip 9, sur la
//! piste Voix (5). Le bouchon y trouve un blanc de 2 à 2,6 s et une sonie
//! hors de la cible.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::{Shown, TestResult};
use crate::client::tests::bench::{PATIENCE, like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::{ItemId, Phase};
use crate::window::checks::{CHECKS, RUN};

/// Le libellé de la pastille de deux alertes.
const BADGE: &str = "2 alertes du contrôle du mix";

/// Le projet de test ; deux alertes à tout contrôle, et trois conseils
/// pour le réseau visé (SV-439) : l'ouverture à revoir, la durée bonne, un
/// titre sous l'interface, le calque 12 à 4 s. Et la prévision (SV-463) :
/// ×0,6 à ×2,4, un levier de durée qui mène à la fin, clip 9, une
/// accroche qui mène au début (SV-480), et un créneau à prévoir.
fn flagged(method: &str, params: &Value) -> Reply {
    answered(
        method,
        params,
        &json!({
            "median": 1.12, "interval": [0.6, 2.4], "posts": 42, "explained": 0.12,
            "levers": [
                { "factor": "duration", "from": "1 à 3 min", "to": "15 à 30 s", "effect": 1.62,
                  "interval": [1.31, 2.04], "word": "probable", "at": "11", "clip_ids": ["9"] },
                { "factor": "hook", "from": "aucune accroche", "to": "Question directe",
                  "effect": 1.3, "interval": [1.12, 1.52], "word": "probable", "at": "0" },
                { "factor": "slot", "from": null, "to": "mardi 18–21 h", "effect": 1.4,
                  "interval": [1.18, 1.7], "word": "probable",
                  "slot": { "day": "tuesday", "hour": 18 } },
            ],
        }),
    )
}

/// Le même projet, sous trente posts terminés sur le réseau.
pub(super) fn scarce(method: &str, params: &Value) -> Reply {
    answered(
        method,
        params,
        &json!({ "silent": "too_few_posts", "posts": 12 }),
    )
}

/// Le projet de test, la prévision `forecast` rendue avec les conseils.
fn answered(method: &str, params: &Value, forecast: &Value) -> Reply {
    if params["name"] == "timeline_inspect" && params["arguments"]["checks"] == true {
        let mut found = json!({
            "count": 2,
            "alerts": [
                { "code": "loudness", "start": "0", "end": "11", "lufs": -18.3 },
                { "code": "dialogue_gap", "start": "2", "end": "2.6",
                  "track_ids": ["5"], "clip_ids": ["9"] },
            ],
            "integrated_lufs": -18.3,
            "true_peak_dbtp": -3.1,
        });
        if let Some(network) = params["arguments"].get("network") {
            found["network"] = network.clone();
            found["advice"] = json!([
                { "code": "opening", "verdict": "review", "source": "consensus",
                  "note": "Rien à lire ni à entendre avant 1 s", "at": "0" },
                { "code": "duration", "verdict": "ok", "source": "consensus",
                  "note": "11,0 s, dans la plage usuelle", "at": "0" },
                { "code": "safe_zone", "verdict": "review", "source": "consensus",
                  "note": "1 titre(s) sous l'interface", "at": "4", "layer_ids": ["12"] },
            ]);
            found["forecast"] = forecast.clone();
        }
        return outcome(&found, false);
    }
    like_main(method, params)
}

/// La fenêtre large, l'onglet « Contrôle » ouvert, le contrôle demandé et
/// rendu.
pub(super) fn checked() -> Result<Shown, Box<dyn std::error::Error>> {
    checked_with(flagged)
}

/// La même fenêtre, contre le bouchon `stub`.
pub(super) fn checked_with(
    stub: fn(&str, &Value) -> Reply,
) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(stub)?;
    shown.until_shown("Voix")?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, CHECKS)
        .click();
    shown.harness.run_steps(2);
    shown
        .harness
        .get_by_role_and_label(Role::Button, RUN)
        .click();
    settle(&mut shown)?;
    shown.harness.run_steps(2);
    Ok(shown)
}

/// Les images, jusqu'à ce que plus aucun appel n'attende sa réponse.
pub(super) fn settle(shown: &mut Shown) -> Result<(), Box<dyn std::error::Error>> {
    shown.harness.step();
    loop {
        shown.harness.step();
        let busy = shown.harness.state().as_ref().is_some_and(
            |window| matches!(window.review().phase(), Phase::Attached(desk) if desk.busy()),
        );
        if !busy {
            break;
        }
        shown
            .rings
            .recv_timeout(PATIENCE)
            .map_err(|_| "contrôle jamais répondu")?;
    }
    Ok(())
}

/// Les `timeline_inspect` avec `checks` que le bouchon a reçus.
pub(super) fn sent(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let checking = |(_, params): &&(String, Value)| {
        params["name"] == "timeline_inspect" && params["arguments"]["checks"] == true
    };
    let requests = record.requests.iter().filter(checking);
    requests
        .map(|(_, params)| params["arguments"].clone())
        .collect()
}

/// LE CRITÈRE de la demande : un seul appel, `checks`, les seuils par
/// défaut, ceux du ticket, et le réseau visé, `TikTok` sans préréglage
/// d'export choisi ; les alertes et les mesures se lisent.
#[test]
fn checking_sends_the_thresholds_and_lists_the_alerts() -> TestResult {
    let shown = checked()?;
    let thresholds = json!({
        "gap": "2/5", "loudness_lufs": -14, "loudness_tolerance_lu": 1,
        "true_peak_dbtp": -1, "music_drop_db": 9,
        "effect_offset": "1/25", "effect_reach": "1/2",
    });
    assert_eq!(
        sent(&shown),
        [json!({ "checks": true, "thresholds": thresholds, "network": "tiktok" })]
    );
    assert!(shown.shows("Sonie \u{2212}18,3 LUFS · crête \u{2212}3,1 dBTP"));
    let gap = shown
        .harness
        .query_by_label_contains("Blanc dans le dialogue");
    assert!(gap.is_some(), "l'alerte du blanc se lit");
    assert!(
        shown
            .harness
            .query_by_label_contains("Sonie hors de la cible")
            .is_some()
    );
    Ok(())
}

/// LE CRITÈRE du clic : la tête de lecture au début du blanc, et la voix
/// choisie.
#[test]
fn a_click_on_an_alert_moves_the_playhead_and_selects_its_clips() -> TestResult {
    let mut shown = checked()?;
    shown
        .harness
        .get_by_label_contains("Blanc dans le dialogue")
        .click();
    shown.harness.run_steps(2);
    let window = shown.harness.state().as_ref().ok_or("fenêtre")?;
    assert_eq!(window.sight.playhead, Timecode::new(2, 1)?);
    assert_eq!(window.hand.chosen(), [ItemId("9".to_owned())]);
    Ok(())
}

/// LE CRITÈRE de la pastille : elle compte les alertes, et « Exporter »
/// ouvre encore son panneau.
#[test]
fn the_export_badge_counts_the_alerts_without_blocking_the_export() -> TestResult {
    let mut shown = checked()?;
    assert!(shown.shows(BADGE));
    assert!(!shown.shows("Lancer"));
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Exporter")
        .click();
    shown.harness.run_steps(3);
    assert!(shown.shows("Lancer"), "le panneau d'export s'ouvre");
    Ok(())
}
