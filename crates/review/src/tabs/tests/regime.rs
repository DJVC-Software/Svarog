//! Les changements de régime à l'écran (SV-461) : un compte dont les vues
//! triplent il y a 20 jours voit, dans l'Analyse, depuis quand son
//! ordinaire a changé et de combien.

use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::analysis::folder;
use super::memo::Jar;
use super::{NOW, Nobody, TestResult, harness, pages, runtime};
use crate::buffer::tests::{Fake, query_of};
use crate::buffer::{BufferKeys, Relay, rfc3339};
use crate::insight::Places;
use crate::tabs::{Tabs, TabsConfig};

const DAY: i64 = 86_400;

/// Soixante posts d'un compte, un par jour ; les 20 derniers font trois
/// fois les vues d'avant.
fn buffer(body: &Value) -> Value {
    let post = |back: i64| {
        let wobble = 1.0 + 0.1 * f64::from(i32::try_from(back * 7 % 5).unwrap_or_default());
        let views = if back <= 20 { 3_000.0 } else { 1_000.0 } * wobble;
        json!({ "node": { "id": format!("p-{back}"), "channelId": "tt",
            "sentAt": rfc3339(NOW - back * DAY), "text": "Une recette",
            "metrics": [{ "type": "views", "value": views.round(), "unit": "count" }] } })
    };
    match query_of(body) {
        "posts" => json!({ "posts": { "edges": (1..=60).map(post).collect::<Vec<_>>() } }),
        "channels" => {
            json!({ "channels": [{ "id": "tt", "name": "cuisine.tt", "service": "tiktok" }] })
        }
        _ => json!({ "account": { "organizations": [{ "id": "org" }] } }),
    }
}

#[test]
fn the_analysis_says_since_when_the_ordinary_of_an_account_changed() -> TestResult {
    let dir = folder("rupture")?;
    let runtime = runtime()?;
    let fake = Fake::new(|_key: &str, body: &Value| Ok(buffer(body)));
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(fake),
        Arc::new(Nobody),
        || NOW,
    );
    let mut keys = BufferKeys::default();
    keys.add("k1")?;
    let mut pages = pages(relay, keys, Box::new(Jar::default()));
    pages.places = Places {
        cache: dir.join("cache"),
        config: dir.join("donnees"),
    };
    let mut harness = harness(Tabs::new(TabsConfig::default(), pages));
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Analyse").click();
    for _ in 0..200 {
        harness.run();
        if harness.query_by_label("Ce qui a changé").is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let said = harness.query_by_label_contains("ton ordinaire a changé (×");
    assert!(said.is_some(), "la rupture n'est pas dite");
    assert!(harness.query_by_label_contains("rupture repérée").is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}
