//! L'étiquetage dans la vue Analyse (SV-438), sur un faux Buffer et un
//! dossier de l'épreuve : la niche d'un compte, le lot écrit pour
//! l'agent, ses étiquettes relues et validées, les niches de
//! l'utilisateur relues sans redémarrer.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::memo::Jar;
use super::{NOW, Nobody, TestResult, harness, pages, runtime};
use crate::buffer::tests::{Fake, query_of};
use crate::buffer::{BufferKeys, Relay};
use crate::insight::Places;
use crate::tabs::{Tabs, TabsConfig};

/// Le Buffer d'un compte de cuisine et de ses deux posts.
fn buffer(body: &Value) -> Value {
    let post = |id: &str, text: &str| {
        json!({ "node": { "id": id, "channelId": "tt",
        "sentAt": crate::buffer::rfc3339(NOW - 86_400), "text": text,
        "metrics": [{ "type": "views", "value": 10.0, "unit": "count" }] } })
    };
    match query_of(body) {
        "posts" => {
            json!({ "posts": { "edges": [post("p-1", "Arrête de rater tes crêpes"), post("p-2", "Belle journée")] } })
        }
        "channels" => {
            json!({ "channels": [{ "id": "tt", "name": "cuisine.tt", "service": "tiktok" }] })
        }
        _ => json!({ "account": { "organizations": [{ "id": "org" }] } }),
    }
}

/// Un dossier neuf pour l'épreuve `name`.
fn folder(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-analyse-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'Analyse ouverte, ses fichiers sous `dir`, la relève rentrée.
fn opened(
    dir: &std::path::Path,
    jar: &Jar,
) -> Result<(Harness<'static, Tabs>, tokio::runtime::Runtime), Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(Fake::new(|_key: &str, body: &Value| Ok(buffer(body)))),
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
fn the_batch_for_the_agent_is_written_and_its_labels_read_back() -> TestResult {
    let dir = folder("lot")?;
    let jar = Jar::default();
    let (mut harness, _runtime) = opened(&dir, &jar)?;
    harness.get_by_label("Faire étiqueter par l'agent").click();
    harness.run();
    let batch = fs::read_to_string(dir.join("cache").join("lot-etiquettes.md"))?;
    assert!(batch.contains("### p-1") && batch.contains("### p-2"));
    let reply = r#"{"version":1,"labels":[{"post":"p-2","hook":"pov","format":"inconnu"}]}"#;
    fs::write(dir.join("cache").join("etiquettes.json"), reply)?;
    harness
        .get_by_label("Relire les étiquettes de l'agent")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("1 posts étiquetés par l'agent. 1 refus")
            .is_some()
    );
    assert!(harness.query_by_label_contains("par l'agent 1").is_some());
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    assert_eq!(file["archive"]["labels"]["agent"]["p-2"]["hook"], "pov");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_reply_that_is_missing_is_said() -> TestResult {
    let dir = folder("absent")?;
    let (mut harness, _runtime) = opened(&dir, &Jar::default())?;
    harness
        .get_by_label("Relire les étiquettes de l'agent")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("etiquettes.json non lu")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_rules_guess_a_hook_and_say_so() -> TestResult {
    let dir = folder("devine")?;
    let (harness, _runtime) = opened(&dir, &Jar::default())?;
    assert!(
        harness
            .query_by_label_contains("devinée 1 · sans 1")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_user_niches_are_read_without_restarting_and_a_wrong_file_is_said() -> TestResult {
    let dir = folder("niches")?;
    let (mut harness, _runtime) = opened(&dir, &Jar::default())?;
    fs::create_dir_all(dir.join("donnees"))?;
    fs::write(
        dir.join("donnees").join("niches.toml"),
        "[[niches]]\nid = \"pottery\"\nfr = \"Poterie\"\nen = \"Pottery\"\n",
    )?;
    harness.run();
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    harness.run();
    assert!(
        harness.query_by_label("Poterie").is_some(),
        "la niche de l'utilisateur est offerte"
    );
    fs::write(dir.join("donnees").join("niches.toml"), "[[niches]")?;
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(dir.join("donnees").join("niches.toml"))?
        .set_modified(later)?;
    harness.run();
    assert!(
        harness
            .query_by_label_contains("niches.toml : catalogue illisible")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
