//! La carte « Stabilisation » de l'inspecteur d'un clip vidéo (SV-522) :
//! chaque geste part en un seul `set_clip { stabilization }`, le réglage
//! entier ; l'analyse en cours dit sa part et s'annule ; tant qu'elle
//! n'est pas finie, la carte dit que le clip se lit tel quel.
//!
//! Le projet est celui de la vidéo de test : sur V1, plan2 (clip 7,
//! média 1) sur [120, 240) pixels. La page et le catalogue du bouchon
//! portent la stabilisation et l'analyse que chaque épreuve demande.

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::extending::chosen;
use super::mouse::{accepts, edits};
use super::titles::retype;
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_100, TEST_MEDIA, outcome};
use crate::client::tests::stub::Reply;
use crate::extension::Offers;

/// La stabilisation du clip 7 quand l'épreuve la met : force 7, le reste
/// à ses valeurs de départ.
fn on() -> Value {
    json!({ "enabled": true, "shakiness": 7, "smoothing": 15, "edges": "black", "zoom": true })
}

/// [`accepts`], le clip 7 portant `steady` dans la page, et le média 1
/// portant `analysis` dans le catalogue.
fn serving(method: &str, params: &Value, (steady, analysis): (&Value, &Value)) -> Reply {
    let (text, key) = match params["name"].as_str() {
        Some("timeline_inspect") => (TEST_100, "clips"),
        Some("media_list") => (TEST_MEDIA, "media"),
        _ => return accepts(method, params),
    };
    let Ok(mut page) = serde_json::from_str::<Value>(text) else {
        return Reply::Error;
    };
    if let Some(rows) = page[key].as_array_mut() {
        for row in rows.iter_mut() {
            if key == "clips" && row["id"] == "7" && !steady.is_null() {
                row["stabilization"] = steady.clone();
            }
            if key == "media" && row["id"] == "1" && !analysis.is_null() {
                row["stabilization"] = json!([analysis]);
            }
        }
    }
    outcome(&page, false)
}

/// Le clip 7 sans stabilisation.
fn plain(method: &str, params: &Value) -> Reply {
    serving(method, params, (&Value::Null, &Value::Null))
}

/// Le clip 7 stabilisé, son analyse aux quatre dixièmes.
fn analyzing(method: &str, params: &Value) -> Reply {
    let analysis = json!({ "shakiness": 7, "state": "analyzing", "progress": 0.42 });
    serving(method, params, (&on(), &analysis))
}

/// Le clip 7 stabilisé, son analyse finie.
fn ready(method: &str, params: &Value) -> Reply {
    let analysis = json!({ "shakiness": 7, "state": "ready" });
    serving(method, params, (&on(), &analysis))
}

/// Le clip 7 stabilisé sur un poste sans libvidstab.
fn unavailable(method: &str, params: &Value) -> Reply {
    let analysis = json!({ "shakiness": 7, "state": "unavailable",
        "reason": "ce ffmpeg n'a pas libvidstab" });
    serving(method, params, (&on(), &analysis))
}

/// Ce que `set_clip` envoie pour le clip 7 et `stabilization`.
fn sent(stabilization: &Value) -> Value {
    json!({ "op": "set_clip", "clip_id": "7", "stabilization": stabilization })
}

/// La fenêtre servie par `script`, le clip 7 choisi.
fn shown(script: fn(&str, &Value) -> Reply) -> Result<Shown, Box<dyn std::error::Error>> {
    chosen(script, Offers::default(), ("V1", 180.0))
}

/// Vrai si un libellé contient `text`.
fn says(shown: &Shown, text: &str) -> bool {
    shown.harness.query_by_label_contains(text).is_some()
}

/// LE CRITÈRE : cocher « Stabiliser le clip » envoie le réglage entier,
/// stabilisé, d'un seul `set_clip`.
#[test]
fn checking_the_box_sends_the_whole_setting_enabled() -> TestResult {
    let mut shown = shown(plain)?;
    shown.harness.get_by_label("Stabiliser le clip").click();
    shown.harness.step();
    shown.until_answered()?;
    let enabled = json!({ "enabled": true, "shakiness": 5, "smoothing": 15,
        "edges": "black", "zoom": true });
    assert_eq!(edits(&shown), [sent(&enabled)]);
    Ok(())
}

/// La force tapée part dans le réglage entier, le reste gardé.
#[test]
fn a_typed_force_is_sent_with_the_rest_kept() -> TestResult {
    let mut shown = shown(ready)?;
    retype(&mut shown, "Force", "9")?;
    let mut stronger = on();
    stronger["shakiness"] = json!(9);
    assert_eq!(edits(&shown), [sent(&stronger)]);
    Ok(())
}

/// LE CRITÈRE : l'analyse en cours dit sa part et que le clip se lit tel
/// quel ; « Annuler l'analyse » envoie l'arrêt seul.
#[test]
fn an_analysis_in_flight_is_told_and_cancelled() -> TestResult {
    let mut shown = shown(analyzing)?;
    assert!(says(&shown, "Analyse · 42 %"), "la barre de l'analyse");
    assert!(says(&shown, "Lu sans stabilisation"), "le clip lu tel quel");
    shown.harness.get_by_label("Annuler l'analyse").click();
    shown.harness.step();
    shown.until_answered()?;
    assert_eq!(edits(&shown), [sent(&json!({ "cancel": true }))]);
    Ok(())
}

/// Une analyse finie se dit prête, sans avertir.
#[test]
fn a_finished_analysis_is_ready_and_nothing_is_told() -> TestResult {
    let shown = shown(ready)?;
    assert!(says(&shown, "Analyse prête"));
    assert!(!says(&shown, "Lu sans stabilisation"));
    Ok(())
}

/// Sans libvidstab, la carte dit pourquoi, et que le clip se lit tel
/// quel.
#[test]
fn without_libvidstab_the_card_says_why() -> TestResult {
    let shown = shown(unavailable)?;
    assert!(says(&shown, "libvidstab"));
    assert!(says(&shown, "Lu sans stabilisation"));
    Ok(())
}
