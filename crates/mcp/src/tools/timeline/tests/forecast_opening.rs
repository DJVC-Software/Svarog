//! L'ouverture et le créneau prévu dans la prévision du brouillon
//! (SV-480), par le protocole : l'accroche se devine dans l'ouverture et
//! la légende avec les indices du fichier de prévision, ses leviers
//! mènent au début, et le créneau prévu prend son niveau, auquel le
//! levier du créneau se compare.

use super::forecast::forecast_with;
use super::*;
use crate::testing;

/// Un banc `TikTok` : l'accroche, le texte d'ouverture et le créneau,
/// chacun avec un levier.
fn bench() -> Value {
    let toward = |to: &str, effect: f64| json!({ "to": to, "effect": effect, "low": 1.1, "high": 1.6, "word": "probable" });
    json!({ "networks": [{
        "network": "tiktok", "posts": 42, "explained": 0.12, "base": 0.0,
        "spread": [-0.5, 0.0, 0.6],
        "hooks": [{ "id": "question", "name": "Question directe",
                    "cues": { "starts": ["pourquoi"], "question": true } }],
        "knobs": [
            { "knob": "hook", "levels": [
                { "name": "question", "mean": 0.3 },
                { "rest": true, "mean": 0.0 },
                { "absent": true, "mean": -0.1, "lever": toward("question", 1.35) },
                { "mean": 0.0 },
            ]},
            { "knob": "opening_text", "levels": [
                { "name": "avec", "value": true, "mean": 0.1 },
                { "name": "sans", "value": false, "mean": -0.1,
                  "lever": toward("avec", 1.2) },
                { "mean": 0.0 },
            ]},
            { "knob": "slot", "levels": [
                { "name": "lundi 9–12 h", "day": 0, "min": 9.0, "max": 12.0, "mean": -0.2,
                  "lever": toward("mardi 18–21 h", 1.5) },
                { "name": "mardi 18–21 h", "day": 1, "min": 18.0, "max": 21.0, "mean": 0.2 },
                { "mean": 0.0, "lever": toward("mardi 18–21 h", 1.2) },
            ]},
        ],
    }]})
}

/// Le levier de `factor` dans `told`.
fn lever<'a>(told: &'a Value, factor: &str) -> Option<&'a Value> {
    let levers = told["levers"].as_array()?;
    levers.iter().find(|lever| lever["factor"] == factor)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_opening_without_a_hook_leads_to_the_start_toward_the_hook() -> TestResult {
    let told = forecast_with(Some(bench()), json!({})).await?;
    if told.get("skipped").is_some() {
        return Ok(());
    }
    let hook = lever(&told, "hook").ok_or(format!("{told}"))?;
    assert_eq!(
        (&hook["from"], &hook["to"], &hook["at"]),
        (
            &json!("aucune accroche"),
            &json!("Question directe"),
            &json!("0")
        )
    );
    let text = lever(&told, "opening_text").ok_or(format!("{told}"))?;
    assert_eq!((&text["from"], &text["at"]), (&json!("sans"), &json!("0")));
    let slot = lever(&told, "slot").ok_or(format!("{told}"))?;
    assert_eq!(slot["from"], Value::Null, "rien de prévu : la moyenne");
    assert_eq!(slot["slot"], json!({ "day": "tuesday", "hour": 18 }));
    assert_eq!(told["median"], json!(0.82), "{told}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_caption_names_the_hook_and_the_planned_slot_is_the_start() -> TestResult {
    let more = json!({
        "caption": "Pourquoi tes pâtes collent ?",
        "slot": { "day": "monday", "hour": 10 },
    });
    let told = forecast_with(Some(bench()), more).await?;
    if told.get("skipped").is_some() {
        return Ok(());
    }
    assert!(lever(&told, "hook").is_none(), "déjà la question : {told}");
    let slot = lever(&told, "slot").ok_or(format!("{told}"))?;
    assert_eq!(slot["from"], json!("lundi 9–12 h"));
    assert_eq!(slot["effect"], json!(1.5));
    assert_eq!(
        told["median"],
        json!(1.0),
        "question +0,3, lundi −0,2 : {told}"
    );
    Ok(())
}

#[tokio::test]
async fn a_planned_slot_goes_with_a_network_and_a_real_hour() -> TestResult {
    let workspace = testing::Workspace::new()?;
    let mut session = testing::Session::serve(testing::server(workspace.path())?);
    let monday = |hour: u32| json!({ "day": "monday", "hour": hour });
    for (arguments, code) in [
        (
            json!({ "checks": true, "slot": monday(9) }),
            "exclusive_params",
        ),
        (
            json!({ "checks": true, "network": "tiktok", "slot": monday(24) }),
            "invalid_params",
        ),
        (
            json!({ "checks": true, "network": "tiktok", "slot": { "day": "lundi", "hour": 9 } }),
            "invalid_params",
        ),
    ] {
        let result = session.call("timeline_inspect", arguments.clone()).await?;
        assert_eq!(result["isError"], json!(true), "{arguments}");
        assert_eq!(result["structuredContent"]["code"], json!(code), "{result}");
    }
    session.end().await?;
    Ok(())
}
