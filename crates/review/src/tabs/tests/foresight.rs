//! La prévision précoce à l'écran (SV-459) : une histoire relevée heure par
//! heure posée dans le fichier de Diffusion, puis relue par une seconde
//! fenêtre. Le post de la veille, loin au-dessus des autres au même âge et
//! qui monte encore, porte « démarre fort » dans le tableau de l'Analyse
//! et dans la Vue d'ensemble ; sa fiche dit sa prévision à J+7, et la
//! carte des prévisions dit combien de fois elles ont été justes.

use std::fs;
use std::path::PathBuf;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::analysis::{folder, opened};
use super::memo::Jar;
use super::{NOW, TestResult};
use crate::tabs::{Stash, Tabs};
use tokio::runtime::Runtime;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// Les vues d'un post de `last` vues finales, à `age`, montant en `tau`
/// heures.
#[expect(clippy::cast_precision_loss, reason = "un âge tient dans un f64")]
fn grown(last: f64, tau: f64, age: i64) -> f64 {
    let hours = age as f64 / 3_600.0;
    (last * (1.0 - (-(hours / tau).powf(0.8)).exp()))
        .round()
        .max(1.0)
}

/// L'histoire de chaque post du fichier de `jar`, heure par heure pendant
/// deux jours puis jour par jour ; le post de la veille monte bien plus
/// vite que les autres.
fn lived(jar: &Jar) -> Result<Jar, Box<dyn std::error::Error>> {
    let mut file: Value = serde_json::from_slice(&jar.bytes())?;
    let entries = file["archive"]["entries"]
        .as_array_mut()
        .ok_or("pas d'histoire")?;
    for entry in entries {
        let at = entry["post"]["at"].as_i64().ok_or("pas de date")?;
        let young = entry["key"] == "p-1";
        let (last, tau) = if young {
            (200_000.0, 100.0)
        } else {
            (
                entry["post"]["harvest"]["views"].as_f64().unwrap_or(1.0),
                8.0,
            )
        };
        let mut ages: Vec<i64> = (1..=48).map(|hours| hours * HOUR).collect();
        ages.extend((3..=40).map(|days| days * DAY));
        let points: Vec<Value> = ages
            .into_iter()
            .filter(|age| at + age < NOW)
            .map(|age| json!({ "t": at + age, "v": grown(last, tau, age), "e": 0.0 }))
            .collect();
        entry["points"] = json!(points);
        entry["post"]["harvest"]["views"] = json!(grown(last, tau, NOW - at));
    }
    let seeded = Jar::default();
    seeded.write(&serde_json::to_vec(&file)?)?;
    Ok(seeded)
}

/// L'Analyse rouverte sur l'histoire posée, ses fichiers sous `dir`.
fn reopened(
    name: &str,
) -> Result<(Harness<'static, Tabs>, Runtime, PathBuf), Box<dyn std::error::Error>> {
    let dir = folder(name)?;
    let jar = Jar::default();
    drop(opened(80, &dir, &jar)?);
    let (harness, runtime) = opened(80, &dir, &lived(&jar)?)?;
    Ok((harness, runtime, dir))
}

#[test]
fn the_table_marks_the_post_that_starts_strong_and_says_how_right_forecasts_were() -> TestResult {
    let (harness, _runtime, dir) = reopened("tableau")?;
    assert!(harness.query_all_by_label("démarre fort").next().is_some());
    assert!(harness.query_by_label("Prévisions précoces").is_some());
    assert!(
        harness
            .query_all_by_label_contains("ces prévisions ont été justes")
            .next()
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_fiche_of_a_young_post_says_its_views_at_seven_days_and_their_range() -> TestResult {
    let (mut harness, _runtime, dir) = reopened("fiche")?;
    // Le plus récent, en tête du tableau.
    let post = "POV : tu rates tes crêpes";
    for _ in 0..2 {
        harness
            .get_all_by_label(post)
            .next()
            .ok_or("pas de post")?
            .scroll_to_me();
        harness.run();
    }
    harness
        .get_all_by_label(post)
        .next()
        .ok_or("pas de post")?
        .click();
    harness.run();
    harness.get_by_label("Prévision à J+7").scroll_to_me();
    harness.run();
    assert!(harness.query_by_label("Prévision à J+7").is_some());
    assert!(
        harness
            .query_all_by_label_contains("8 fois sur 10 entre")
            .next()
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_overview_lists_the_posts_that_start() -> TestResult {
    let (mut harness, _runtime, dir) = reopened("ensemble")?;
    harness.get_by_label("Vue d'ensemble").click();
    harness.run();
    assert!(harness.query_by_label("Posts qui démarrent").is_some());
    assert!(harness.query_all_by_label("démarre fort").next().is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}
