//! Ce que Diffusion garde d'une ouverture à l'autre (SV-416), sur un faux
//! Buffer qui compte ses appels : une première fenêtre relève et écrit, la
//! suivante relit le fichier, à l'heure que l'épreuve choisit.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use super::{NOW, Nobody, TestResult, count, harness, pages, runtime};
use crate::buffer::tests::{Fake, world};
use crate::buffer::{BufferError, BufferKeys, Relay};
use crate::tabs::{Stash, Tabs, TabsConfig};

const DAY: i64 = 86_400;
/// La vue d'ensemble d'une relève : le total des vues sur trente jours.
const FIGURES: &str = "4\u{a0}000";
/// Où ce total se montre : sa tuile, et la barre de son seul compte
/// (SV-425).
const SHOWN: usize = 2;
/// La File d'attente d'un bureau lu.
const QUEUE: &str = "À venir · 1";
/// La clé des épreuves, qui ne doit jamais entrer dans le fichier.
const KEY: &str = "cle-secrete-buffer";

/// Le fichier en mémoire, partagé entre les fenêtres d'une épreuve.
#[derive(Clone, Debug, Default)]
pub(crate) struct Jar(Arc<Mutex<Vec<u8>>>);

impl Jar {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn set(&self, bytes: &[u8]) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = bytes.to_vec();
    }
}

impl Stash for Jar {
    fn read(&self) -> Vec<u8> {
        self.bytes()
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.set(bytes);
        Ok(())
    }
}

/// Un Buffer qui rend des chiffres et une file d'attente, et compte les
/// appels dans `calls`.
fn counted(calls: &Arc<AtomicUsize>) -> Fake {
    Fake::new(counting(calls))
}

/// Ce que répond le Buffer de [`counted`] : un post programmé dans la
/// file.
fn counting(
    calls: &Arc<AtomicUsize>,
) -> impl Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync + use<> {
    let figures = world(
        &[("tiktok-djvc", "tiktok")],
        &[
            ("tiktok-djvc", NOW - DAY, 1_500.0, 150.0),
            ("tiktok-djvc", NOW - 20 * DAY, 2_500.0, 50.0),
        ],
    );
    let queue = json!({ "posts": { "edges": [{ "node": {
        "id": "p-1", "status": "scheduled", "dueAt": "2030-01-01T10:00:00Z",
        "text": "à venir", "channelId": "tiktok-djvc" } }] } });
    let calls = Arc::clone(calls);
    move |key, body: &Value| {
        calls.fetch_add(1, Ordering::SeqCst);
        let query = body["query"].as_str().unwrap_or_default();
        if query.contains("query Queue") {
            Ok(queue.clone())
        } else {
            figures(key, body)
        }
    }
}

/// Diffusion ouverte sur `keys`, `graphql` pour Buffer, `jar` pour
/// fichier, à l'heure `clock`.
fn opened(
    keys: &[&str],
    graphql: Fake,
    jar: &Jar,
    clock: fn() -> i64,
) -> Result<(Harness<'static, Tabs>, Runtime), Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(graphql),
        Arc::new(Nobody),
        clock,
    );
    let mut owned = BufferKeys::default();
    for key in keys {
        owned.add(key)?;
    }
    let tabs = Tabs::new(
        TabsConfig::default(),
        pages(relay, owned, Box::new(jar.clone())),
    );
    let mut harness = harness(tabs);
    harness.get_by_label("Diffusion").click();
    harness.run();
    Ok((harness, runtime))
}

/// Dessine jusqu'à ce que `done`, deux secondes au plus.
fn until(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..200 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Vrai si rien ne court plus.
fn quiet(harness: &Harness<'_, Tabs>) -> bool {
    ["Relève en cours…", "Lecture en cours…"]
        .iter()
        .all(|label| harness.query_by_label(label).is_none())
        && harness.query_by_label_contains("mise à jour").is_none()
}

/// Un fichier écrit par une première fenêtre, qui a vu la Vue d'ensemble
/// et la File d'attente à l'heure `NOW`.
fn written() -> Result<Jar, Box<dyn std::error::Error>> {
    let jar = Jar::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let (mut harness, _runtime) = opened(&[KEY], counted(&calls), &jar, || NOW)?;
    until(&mut harness, |harness| {
        quiet(harness) && count(harness, FIGURES) == SHOWN
    });
    harness.get_by_label("File d'attente").click();
    until(&mut harness, |harness| {
        quiet(harness) && harness.query_by_label(QUEUE).is_some()
    });
    if jar.bytes().is_empty() {
        return Err("rien d'écrit".into());
    }
    Ok(jar)
}

#[test]
fn a_fresh_file_is_shown_at_opening_without_any_call_to_buffer() -> TestResult {
    let jar = written()?;
    let calls = Arc::new(AtomicUsize::new(0));
    let (mut harness, _runtime) = opened(&[KEY], counted(&calls), &jar, || NOW + 60)?;
    assert_eq!(count(&harness, FIGURES), SHOWN);
    assert!(
        harness
            .query_by_label_contains("Chiffres relevés le ")
            .is_some()
    );
    harness.get_by_label("File d'attente").click();
    harness.run();
    assert!(harness.query_by_label(QUEUE).is_some());
    harness.get_by_label("Montage").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    harness.run();
    harness.get_by_label("Vue d'ensemble").click();
    harness.run();
    assert_eq!(count(&harness, FIGURES), SHOWN);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "aucun appel à Buffer");
    Ok(())
}

#[test]
fn an_old_file_is_shown_then_refreshed_behind_it() -> TestResult {
    let jar = written()?;
    let calls = Arc::new(AtomicUsize::new(0));
    let late = || NOW + 16 * 60;
    let (held, gate) = Fake::held(counting(&calls));
    let (mut harness, _runtime) = opened(&[KEY], held, &jar, late)?;
    assert_eq!(count(&harness, FIGURES), SHOWN, "montré avant la relève");
    assert!(harness.query_by_label_contains("· mise à jour…").is_some());
    gate.add_permits(1);
    until(&mut harness, quiet);
    assert!(calls.load(Ordering::SeqCst) > 0, "relu chez Buffer");
    assert_eq!(count(&harness, FIGURES), SHOWN);
    Ok(())
}

#[test]
fn a_failed_refresh_keeps_the_kept_figures_and_says_why() -> TestResult {
    let jar = written()?;
    let down = Fake::new(|_, _| Err(BufferError::Unreachable("délai dépassé".into())));
    let (mut harness, _runtime) = opened(&[KEY], down, &jar, || NOW + 16 * 60)?;
    until(&mut harness, quiet);
    assert_eq!(count(&harness, FIGURES), SHOWN);
    let said = "clé 1 : Buffer injoignable : délai dépassé";
    assert!(harness.query_by_label(said).is_some());
    Ok(())
}

#[test]
fn the_file_of_other_keys_is_never_shown() -> TestResult {
    let jar = written()?;
    let (held, _gate) = Fake::held(|_, _| Ok(Value::Null));
    let (harness, _runtime) = opened(&["une-autre-cle"], held, &jar, || NOW + 60)?;
    assert_eq!(count(&harness, FIGURES), 0);
    assert!(harness.query_by_label("Relève en cours…").is_some());
    Ok(())
}

#[test]
fn an_unreadable_file_or_one_of_another_version_is_ignored() -> TestResult {
    let jar = written()?;
    let text = String::from_utf8(jar.bytes())?;
    let foreign = text.replacen("\"version\":1", "\"version\":999", 1);
    assert_ne!(foreign, text, "la version se lit dans le fichier");
    for bytes in [b"{\"version\":1,".to_vec(), foreign.into_bytes()] {
        jar.set(&bytes);
        let (held, _gate) = Fake::held(|_, _| Ok(Value::Null));
        let (harness, _runtime) = opened(&[KEY], held, &jar, || NOW + 60)?;
        assert_eq!(count(&harness, FIGURES), 0);
        assert!(harness.query_by_label("Relève en cours…").is_some());
    }
    Ok(())
}

#[test]
fn the_file_never_holds_the_key() -> TestResult {
    let jar = written()?;
    let text = String::from_utf8(jar.bytes())?;
    assert!(text.contains("tiktok-djvc"), "le fichier garde les comptes");
    assert!(!text.contains(KEY), "la clé est dans le fichier");
    Ok(())
}

#[test]
fn the_file_keeps_the_history_of_each_post() -> TestResult {
    let jar = written()?;
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    let entries = file["archive"]["entries"]
        .as_array()
        .ok_or("sans histoire")?;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["points"][0]["t"], NOW);
    Ok(())
}

#[test]
fn a_file_written_before_the_history_is_still_shown() -> TestResult {
    let jar = written()?;
    let mut file: Value = serde_json::from_slice(&jar.bytes())?;
    file.as_object_mut()
        .ok_or("pas un objet")?
        .remove("archive");
    jar.set(&serde_json::to_vec(&file)?);
    let calls = Arc::new(AtomicUsize::new(0));
    let (harness, _runtime) = opened(&[KEY], counted(&calls), &jar, || NOW + 60)?;
    assert_eq!(count(&harness, FIGURES), SHOWN);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "aucun appel à Buffer");
    Ok(())
}
