//! L'onglet « Générer » des sources (SV-472), contre un `ElevenLabs`
//! simulé par un service local, le trousseau en mémoire : la demande part
//! d'un clic, sa carte revient avec ses gestes, et « Poser » fait entrer
//! le résultat au projet par `media_import`, comme un son de la
//! bibliothèque.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::importing::imports;
use super::{Shown, TestResult};
use crate::client::Wake;
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::ProjectPath;
use crate::provider::tests::keyring::Memory;
use crate::provider::tests::web::{Answer, Seen, Web};
use crate::provider::{Book, Endpoints, Providers, Setup};

struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

fn whoosh(_: &Seen) -> Answer {
    (200, "audio/mpeg", b"ID3-whoosh".to_vec())
}

/// Le projet de test, qui importe tout ce qu'on lui donne.
fn importing(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("media_import") => outcome(&json!({ "media_id": "10" }), false),
        _ => like_main(method, params),
    }
}

/// Un dossier neuf pour l'épreuve `name`.
fn fresh(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-onglet-{name}-{}", std::process::id()));
    let _absent = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bibliotheque").join("Bruitages"))?;
    Ok(dir)
}

/// La fenêtre large, l'onglet Générer ouvert sur `dir`, `book` retenu et
/// `ElevenLabs` simulé à `base`.
fn generating(
    dir: &Path,
    runtime: &tokio::runtime::Runtime,
    (book, base): (&str, &str),
) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(importing)?;
    shown.until_shown("V1")?;
    let keyring = Memory::default();
    keyring.put("elevenlabs", "cle-de-test-7890");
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
        (Book::read(book.as_bytes()), setup),
    );
    let project = ProjectPath::new(dir.join("essai.svarog"))?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.shelve(dir.join("bibliotheque"));
    window.forge(
        Rc::new(RefCell::new(providers)),
        &project,
        &dir.join("ecriture"),
    );
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Générer")
        .click();
    shown.harness.step();
    Ok(shown)
}

/// Une image toutes les dix millisecondes jusqu'à ce que `label` soit
/// montré : un envoi fini ne réveille personne ici.
fn arrived(shown: &mut Shown, label: &str) -> TestResult {
    let start = std::time::Instant::now();
    while !shown.shows(label) {
        if start.elapsed() > std::time::Duration::from_secs(5) {
            return Err(format!("{label} jamais vu").into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        shown.harness.step();
    }
    Ok(())
}

const READY: &str = r#"{"plugged": ["elevenlabs"], "consents": ["elevenlabs"]}"#;

/// LE CRITÈRE : un clic sur Envoyer fait revenir une carte qu'on reprend
/// (Encore, Plus court, Variante) et qu'on pose, par `media_import` du
/// fichier gardé à côté du projet.
#[test]
fn a_sent_request_comes_back_as_a_card_that_lays_on_the_timeline() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("envoi")?);
    let web = Web::start(&runtime, whoosh)?;
    let mut shown = generating(&dir, &runtime, (READY, &web.base))?;
    assert!(shown.shows("Coût : non annoncé par le fournisseur"));
    if let Some(forge) = shown
        .harness
        .state_mut()
        .as_mut()
        .and_then(|window| window.forge.as_mut())
    {
        forge.draft.prompt = "Un whoosh court".into();
    }
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Envoyer")
        .click();
    arrived(&mut shown, "1-un-whoosh-court.mp3")?;
    for gesture in [
        "Encore",
        "Plus court",
        "Variante",
        "Ajouter à la bibliothèque",
    ] {
        assert!(shown.shows(gesture), "{gesture} absent");
    }
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Poser")
        .click();
    shown.harness.step();
    let generated = dir.join("generer").join("1-un-whoosh-court.mp3");
    shown.until(|shown| !imports(shown).is_empty())?;
    assert_eq!(
        imports(&shown)[0]["path"],
        json!(generated.to_string_lossy())
    );
    Ok(())
}

/// LE CRITÈRE : un fournisseur qui ne prend pas d'exemple le dit à la
/// place de la zone de l'exemple.
#[test]
fn a_provider_without_examples_says_so_in_place_of_the_example() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("exemple")?);
    let shown = generating(&dir, &runtime, (READY, "http://127.0.0.1:9"))?;
    assert!(shown.shows("Exemple : ce fournisseur n'en prend pas."));
    Ok(())
}

#[test]
fn without_a_plugged_provider_the_tab_says_where_to_plug_one() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("vide")?);
    let shown = generating(&dir, &runtime, ("{}", "http://127.0.0.1:9"))?;
    assert!(shown.shows("Aucun fournisseur branché ne fait : bruitage. Réglages › Fournisseurs."));
    Ok(())
}
