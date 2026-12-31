//! L'onglet Générer hors de l'écran (SV-472) : un envoi qui revient en
//! fichier à côté du projet, un fil gardé sans clé et relu sans rien
//! refaire, et un résultat rangé dans la bibliothèque. `ElevenLabs` est
//! simulé par un service local ; le trousseau est en mémoire.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Forge, Outcome, store};
use crate::client::Wake;
use crate::domain::ProjectPath;
use crate::provider::tests::keyring::Memory;
use crate::provider::tests::web::{Answer, Seen, Web};
use crate::provider::tests::{TestResult, runtime};
use crate::provider::{Book, Capability, Endpoints, Providers, Setup};

const KEY: &str = "cle-de-test-3456";

struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

fn wav(_: &Seen) -> Answer {
    (200, "audio/mpeg", b"ID3-whoosh".to_vec())
}

/// Un dossier neuf pour l'épreuve `name`.
fn fresh(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-generer-{name}-{}", std::process::id()));
    let _absent = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'onglet du projet `dir/essai.svarog`, `ElevenLabs` branché, confirmé
/// et simulé à `base`.
fn forge(runtime: &tokio::runtime::Runtime, dir: &Path, base: &str) -> Result<Forge, String> {
    let keyring = Memory::default();
    keyring.put("elevenlabs", KEY);
    let book = Book::read(br#"{"plugged": ["elevenlabs"], "consents": ["elevenlabs"]}"#);
    let setup = Setup {
        endpoints: Endpoints {
            elevenlabs: base.into(),
            ..Endpoints::default()
        },
        work: dir.join("travail"),
        local: None,
    };
    let providers = Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring),
        Arc::new(Asleep),
        (book, setup),
    );
    let project = ProjectPath::new(dir.join("essai.svarog")).map_err(|error| error.to_string())?;
    Ok(Forge::new(Rc::new(RefCell::new(providers)), &project))
}

/// Range les envois jusqu'à ce qu'aucun tour ne soit plus en vol.
fn settled(forge: &mut Forge) -> Result<(), String> {
    let start = Instant::now();
    loop {
        forge.settle();
        let flying = forge
            .thread
            .turns
            .iter()
            .any(|turn| turn.outcome == Outcome::Waiting);
        if !flying {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err("toujours en vol".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn whoosh(forge: &mut Forge) {
    forge.draft.kind = Capability::Effect;
    forge.draft.prompt = "Un whoosh court".into();
    forge.draft.seconds = Some(2.0);
}

/// LE CRITÈRE : un envoi revient en fichier dans le fil, gardé avec le
/// projet, et la clé n'est écrite nulle part.
#[test]
fn a_sent_effect_lands_beside_the_project_and_the_thread_keeps_no_key() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("envoi")?);
    let web = Web::start(&runtime, wav)?;
    let mut forge = forge(&runtime, &dir, &web.base)?;
    whoosh(&mut forge);
    forge.send()?;
    settled(&mut forge)?;
    let file = forge.file(1).ok_or("aucun fichier")?;
    assert_eq!(std::fs::read(&file)?, b"ID3-whoosh");
    assert_eq!(file, dir.join("generer").join("1-un-whoosh-court.mp3"));
    assert_eq!(web.seen()[0].json()["duration_seconds"], 2.0);
    let thread = std::fs::read_to_string(dir.join("generer").join(store::THREAD))?;
    assert!(
        thread.contains("elevenlabs") && !thread.contains(KEY),
        "{thread}"
    );
    Ok(())
}

/// LE CRITÈRE : relu, un envoi resté en vol n'est pas refait ; il attend
/// un geste.
#[test]
fn a_request_in_flight_is_read_back_interrupted_and_never_resent() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("relu")?);
    let web = Web::start(&runtime, wav)?;
    let mut first = forge(&runtime, &dir, "http://127.0.0.1:9")?;
    whoosh(&mut first);
    first.send()?;
    drop(first);
    let mut again = forge(&runtime, &dir, &web.base)?;
    again.settle();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(again.thread.turns[0].outcome, Outcome::Interrupted);
    assert!(web.seen().is_empty(), "refait sans geste");
    Ok(())
}

/// LE CRITÈRE : un exemple que le fournisseur ne prend pas est dit, et
/// rien ne part.
#[test]
fn an_example_the_provider_does_not_take_is_said_before_sending() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("exemple")?);
    let web = Web::start(&runtime, wav)?;
    let mut forge = forge(&runtime, &dir, &web.base)?;
    whoosh(&mut forge);
    forge.draft.reference = Some(dir.join("modele.wav"));
    let refused = forge.send().err().unwrap_or_default();
    assert!(
        refused.contains("ne prend pas de son d'exemple"),
        "{refused}"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(web.seen().is_empty() && forge.thread.turns.is_empty());
    Ok(())
}

#[test]
fn shorter_sends_the_same_request_at_half_its_duration() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("court")?);
    let web = Web::start(&runtime, wav)?;
    let mut forge = forge(&runtime, &dir, &web.base)?;
    whoosh(&mut forge);
    forge.send()?;
    settled(&mut forge)?;
    forge.shorter(1);
    settled(&mut forge)?;
    forge.again(1);
    settled(&mut forge)?;
    let durations: Vec<f64> = web
        .seen()
        .iter()
        .filter_map(|seen| seen.json()["duration_seconds"].as_f64())
        .collect();
    assert_eq!(durations, [2.0, 1.0, 2.0]);
    Ok(())
}

#[test]
fn a_variant_puts_the_request_back_in_the_field_without_sending() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("variante")?);
    let web = Web::start(&runtime, wav)?;
    let mut forge = forge(&runtime, &dir, &web.base)?;
    whoosh(&mut forge);
    forge.send()?;
    settled(&mut forge)?;
    forge.vary(1);
    assert_eq!(forge.draft.prompt, "Un whoosh court");
    assert_eq!(forge.draft.seconds, Some(2.0));
    assert_eq!(web.seen().len(), 1);
    Ok(())
}

/// LE CRITÈRE : un bruitage généré se range sous son nom, au format de la
/// bibliothèque de bruitages, et devient posable par `add_sfx`.
#[test]
fn a_generated_effect_is_shelved_under_its_name_where_add_sfx_finds_it() -> TestResult {
    let (runtime, dir) = (runtime()?, fresh("rangement")?);
    let web = Web::start(&runtime, wav)?;
    let mut forge = forge(&runtime, &dir, &web.base)?;
    whoosh(&mut forge);
    forge.send()?;
    settled(&mut forge)?;
    let library = dir.join("bibliotheque");
    forge.shelve(1, &library, "Whoosh doux");
    let effects = library.join("Bruitages");
    let sounds = svarog_media::sfx::catalog(&effects)?;
    let found = sounds
        .iter()
        .find(|sound| sound.name == "whoosh-doux")
        .ok_or("nom absent")?;
    let names: Vec<String> = found
        .variants
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["whoosh-doux-elevenlabs-1.mp3"]);
    assert_eq!(
        forge.thread.turns[0].shelved.as_deref(),
        Some("Bruitages/whoosh-doux")
    );
    Ok(())
}

mod writing;
