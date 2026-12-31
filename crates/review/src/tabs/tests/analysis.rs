//! La vue Analyse (SV-437) sur un faux Buffer : le manque de données dit, les constats et suggestions d'un compte qui a
//! de quoi, le rapport écrit pour l'agent, le détail d'un post et son
//! étiquette posée à la main.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::memo::Jar;
use super::{NOW, Nobody, TestResult, harness, pages, runtime};
use crate::buffer::tests::{Fake, query_of};
use crate::buffer::{BufferKeys, Relay, rfc3339};
use crate::insight::Places;
use crate::tabs::{Tabs, TabsConfig};

const DAY: i64 = 86_400;

/// Un compte de cuisine de `count` posts, un par jour : un sur deux pose une
/// question et fait trois fois les vues des autres.
fn buffer(count: i64, body: &Value) -> Value {
    let post = |back: i64| {
        let asked = back % 2 == 0;
        let text = if asked {
            "Pourquoi tes crêpes ratent ?"
        } else {
            "POV : tu rates tes crêpes"
        };
        let views = if asked { 3_000.0 } else { 1_000.0 };
        json!({ "node": { "id": format!("p-{back}"), "channelId": "tt", "sentAt": rfc3339(NOW - back * DAY),
            "text": text, "metrics": [{ "type": "views", "value": views, "unit": "count" }] } })
    };
    match query_of(body) {
        "posts" => json!({ "posts": { "edges": (1..=count).map(post).collect::<Vec<_>>() } }),
        "channels" => {
            json!({ "channels": [{ "id": "tt", "name": "cuisine.tt", "service": "tiktok" }] })
        }
        _ => json!({ "account": { "organizations": [{ "id": "org" }] } }),
    }
}

pub(super) fn folder(name: &str) -> std::io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-analyse-vue-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'Analyse ouverte sur `count` posts, ses fichiers sous `dir`.
pub(super) fn opened(
    count: i64,
    dir: &Path,
    jar: &Jar,
) -> Result<(Harness<'static, Tabs>, tokio::runtime::Runtime), Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let fake = Fake::new(move |_key: &str, body: &Value| Ok(buffer(count, body)));
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(fake),
        Arc::new(Nobody),
        || NOW,
    );
    let mut keys = BufferKeys::default();
    keys.add("k1")?;
    let mut pages = pages(relay, keys, Box::new(jar.clone()));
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
        if harness.query_by_label("cuisine.tt").is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok((harness, runtime))
}

#[test]
fn a_few_posts_are_said_to_be_not_enough() -> TestResult {
    let dir = folder("peu")?;
    let (harness, _runtime) = opened(8, &dir, &Jar::default())?;
    assert!(
        harness
            .query_by_label("Pas assez de données pour un constat")
            .is_some()
    );
    assert!(
        harness
            .query_by_label_contains("3 posts comparables à leur compte, sur 8 relevés")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn enough_posts_show_what_works_and_what_to_try() -> TestResult {
    let dir = folder("assez")?;
    let (harness, _runtime) = opened(40, &dir, &Jar::default())?;
    assert!(harness.query_by_label("Ce qui marche maintenant").is_some());
    // Démêlée en tête, décrite plus bas : deux lignes, un même niveau.
    assert!(
        harness
            .query_all_by_label_contains("Accroche : Question directe")
            .count()
            >= 1
    );
    assert!(harness.query_by_label("Décrit et démêlé").is_some());
    assert!(
        harness
            .query_by_label_contains("Privilégie l'accroche « Question directe »")
            .is_some()
    );
    assert!(harness.query_by_label("Grille des créneaux").is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_report_for_the_agent_is_written_in_the_cache() -> TestResult {
    let dir = folder("rapport")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    harness
        .get_by_role_and_label(Role::Button, "Rapport pour l'agent")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Rapport écrit dans")
            .is_some()
    );
    let report = fs::read_to_string(dir.join("cache").join("rapport-analyse.md"))?;
    assert!(report.contains("## Démêlé") && report.contains("Accroche : Question directe"));
    assert!(report.contains("## Les 20 meilleurs") && report.contains("Pourquoi tes crêpes"));
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Ouvre le premier post qui pose la question.
pub(super) fn open(harness: &mut Harness<'static, Tabs>) -> TestResult {
    open_nth(harness, 0)
}

/// Ouvre le post de rang `rank` parmi ceux qui posent la question, du plus
/// récent au plus ancien.
fn open_nth(harness: &mut Harness<'static, Tabs>, rank: usize) -> TestResult {
    let post = "Pourquoi tes crêpes ratent ?";
    harness
        .get_all_by_label(post)
        .nth(rank)
        .ok_or("pas de post")?
        .scroll_to_me();
    harness.run();
    harness
        .get_all_by_label(post)
        .nth(rank)
        .ok_or("pas de post")?
        .click();
    harness.run();
    Ok(())
}

/// Choisit `entry` dans le menu qui montre `value`.
fn choose(harness: &mut Harness<'static, Tabs>, value: &str, entry: &str) -> TestResult {
    combo(harness, value).ok_or("pas de menu")?.scroll_to_me();
    harness.run();
    combo(harness, value).ok_or("pas de menu")?.click();
    harness.run();
    harness.get_by_label(entry).scroll_to_me();
    harness.run();
    harness.get_by_label(entry).click();
    harness.run();
    Ok(())
}

#[test]
fn a_post_opens_with_its_place_against_its_account() -> TestResult {
    let dir = folder("detail")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    // Le deuxième, publié il y a quatre jours : le premier n'a que deux jours.
    open_nth(&mut harness, 1)?;
    assert!(
        harness
            .query_by_label("Vues depuis la publication")
            .is_some()
    );
    // 3 000 vues contre une médiane de 2 000 : les 20 posts d'avant
    // alternent 3 000 et 1 000.
    let said = "×1,5 la médiane des 20 posts d'avant de son compte";
    assert!(harness.query_by_label_contains(said).is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_post_younger_than_three_days_is_said_too_recent() -> TestResult {
    let dir = folder("recent")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    open(&mut harness)?;
    assert!(
        harness
            .query_by_label_contains("Trop récent pour se comparer")
            .is_some()
    );
    assert!(
        harness.query_all_by_label("trop récent").next().is_some(),
        "dans le tableau aussi"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_view_says_how_many_gaps_were_tested_and_kept() -> TestResult {
    let dir = folder("ecarts")?;
    let (harness, _runtime) = opened(40, &dir, &Jar::default())?;
    assert!(
        harness
            .query_all_by_label_contains("écarts testés, ")
            .next()
            .is_some()
    );
    assert!(
        harness
            .query_all_by_label_contains("va avec ×")
            .next()
            .is_some()
    );
    assert!(
        harness
            .query_all_by_label_contains("8 fois sur 10, un post comme ça fait entre")
            .next()
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_hook_set_by_hand_is_said_and_kept() -> TestResult {
    let dir = folder("main")?;
    let jar = Jar::default();
    let (mut harness, _runtime) = opened(40, &dir, &jar)?;
    open(&mut harness)?;
    choose(&mut harness, "Question directe", "Défi")?;
    assert!(harness.query_by_label("à la main").is_some());
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    assert_eq!(
        file["archive"]["labels"]["hand"]["p-2"]["hook"],
        "challenge"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Le menu qui montre `value`.
fn combo<'a>(harness: &'a Harness<'static, Tabs>, value: &str) -> Option<egui_kittest::Node<'a>> {
    harness
        .get_all_by_role(Role::ComboBox)
        .find(|node| node.value().as_deref() == Some(value))
}

#[test]
fn the_analysis_leaves_what_the_server_needs_to_foresee_a_draft() -> TestResult {
    let dir = folder("prevision")?;
    let (_harness, _runtime) = opened(8, &dir, &Jar::default())?;
    let written = fs::read(dir.join("cache").join("prevision.json"))?;
    let read: Value = serde_json::from_slice(&written)?;
    let networks = read["networks"].as_array().ok_or("networks")?;
    assert!(!networks.is_empty(), "{read}");
    assert!(
        networks
            .iter()
            .all(|bench| bench["silent"] == "too_few_posts"),
        "huit posts ne suffisent à aucun réseau : {read}"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
