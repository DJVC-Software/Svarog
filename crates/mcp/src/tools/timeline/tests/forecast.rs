//! La prévision du brouillon par le protocole (SV-463) : `checks` avec
//! `network`, le fichier de prévision posé par le test là où Diffusion
//! l'écrirait, sur un projet monté par le test.

use std::fs;

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted, tone};
use super::*;

/// Un banc `TikTok` : la durée et la musique, chacune avec un levier
/// depuis le niveau du montage de test.
fn bench(posts: usize, silent: Option<&str>) -> Value {
    json!({ "networks": [{
        "network": "tiktok", "posts": posts, "silent": silent,
        "explained": 0.12, "base": 0.1, "spread": [-0.5, 0.0, 0.6],
        "knobs": [
            { "knob": "duration", "levels": [
                { "name": "moins de 15 s", "min": 0.0, "max": 15.0, "mean": -0.2,
                  "lever": { "to": "15 à 30 s", "effect": 1.6, "low": 1.3, "high": 2.0,
                             "word": "probable" } },
                { "name": "15 à 30 s", "min": 15.0, "max": 30.0, "mean": 0.27 },
                { "mean": 0.0 },
            ]},
            { "knob": "music", "levels": [
                { "name": "avec", "value": true, "mean": -0.1,
                  "lever": { "to": "sans", "effect": 1.2, "low": 1.05, "high": 1.4,
                             "word": "probable" } },
                { "name": "sans", "value": false, "mean": 0.1 },
                { "mean": 0.0 },
            ]},
            { "knob": "slot", "levels": [{ "mean": 0.0 }] },
        ],
    }]})
}

/// La prévision du montage de test, `file` posé ou non.
async fn forecast(written: Option<Value>) -> Result<Value, Box<dyn StdError>> {
    forecast_with(written, json!({})).await
}

/// La même, avec les arguments `more` en plus de `checks` et `network`.
pub(super) async fn forecast_with(
    written: Option<Value>,
    more: Value,
) -> Result<Value, Box<dyn StdError>> {
    let Some(machine) = Machine::detect().await? else {
        return Ok(json!({ "skipped": true }));
    };
    let workspace = Workspace::new()?;
    let file = workspace.path().join("prevision.json");
    if let Some(written) = written {
        fs::write(&file, written.to_string())?;
    }
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server.with_forecasts(file));
    let ops = vec![
        laid("Voix A", "0.4", &voice, "2"),
        laid("Musique", "0", &voice, "2"),
    ];
    mounted(&mut session, &workspace, ops).await?;
    let mut aimed = json!({ "checks": true, "network": "tiktok" });
    if let (Some(fields), Some(more)) = (aimed.as_object_mut(), more.as_object()) {
        fields.extend(more.clone());
    }
    let result = session.call("timeline_inspect", aimed).await?;
    session.end().await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"]["forecast"].clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_draft_is_placed_against_the_ordinary_with_its_levers() -> TestResult {
    let told = forecast(Some(bench(42, None))).await?;
    if told.get("skipped").is_some() {
        return Ok(());
    }
    assert_eq!(told["median"], json!(0.82), "{told}");
    assert_eq!(told["interval"], json!([0.5, 1.49]), "{told}");
    assert_eq!(
        (&told["posts"], &told["explained"]),
        (&json!(42), &json!(0.12))
    );
    let levers = told["levers"].as_array().ok_or("levers")?;
    assert_eq!(levers.len(), 2, "{told}");
    let longer = &levers[0];
    assert_eq!(
        (&longer["factor"], &longer["from"], &longer["to"]),
        (
            &json!("duration"),
            &json!("moins de 15 s"),
            &json!("15 à 30 s")
        )
    );
    assert_eq!(longer["at"], json!("2.4"), "la fin du montage");
    assert_eq!(longer["interval"], json!([1.3, 2.0]));
    let quieter = &levers[1];
    assert_eq!(
        quieter["clip_ids"].as_array().map(Vec::len),
        Some(1),
        "{told}"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn under_thirty_posts_the_forecast_says_why_it_is_silent() -> TestResult {
    let told = forecast(Some(bench(12, Some("too_few_posts")))).await?;
    if told.get("skipped").is_some() {
        return Ok(());
    }
    assert_eq!(told, json!({ "silent": "too_few_posts", "posts": 12 }));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_analysis_the_forecast_is_silent() -> TestResult {
    let told = forecast(None).await?;
    if told.get("skipped").is_some() {
        return Ok(());
    }
    assert_eq!(told, json!({ "silent": "no_analysis" }));
    Ok(())
}
