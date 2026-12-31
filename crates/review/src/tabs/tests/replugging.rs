//! Recharger rebranche les connecteurs d'extension (SV-507) : l'exemple
//! complet Carnet (`examples/extensions/carnet`), activé puis désactivé
//! dans Réglages › Extensions, lancé pour de bon contre son faux serveur
//! local, comme `extension/outlet/tests/carnet.rs`. Aucun vrai service.
//!
//! **Sans Python ou sans le SDK MCP**, l'épreuve n'est pas jouée : l'exemple
//! dépend d'un paquet que le dépôt n'installe pas (`carnet.rs` le dit).

use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_platform::secret::SecretString;
use tokio::runtime::Runtime;

use super::memo::Jar;
use super::{NOW, Nobody, TestResult, count, harness, pages, runtime};
use crate::buffer::tests::Fake;
use crate::buffer::{BufferKeys, Relay};
use crate::connector::{Connector, Vault};
use crate::extension::outlet::tests::carnet::{Seen, examples, fake_carnet};
use crate::extension::{Catalog, Outlets, RELOAD, Trust};
use crate::provider::tests::keyring::Memory;
use crate::tabs::{Tabs, TabsConfig};

/// La case de l'exemple dans Réglages › Extensions.
const BOX: &str = "Carnet 0.1.0";
/// Ce que la ligne du connecteur dit dans Réglages › Comptes d'une
/// capacité qu'il n'a pas, que le manifeste de l'exemple explique.
const LISTED: &str = "Supprimer : l'API de Carnet ne supprime pas un post";
/// La carte des clés du connecteur dans Diffusion › Connexions.
const CARD: &str = "Comptes Carnet";

/// Les onglets sur les exemples de `examples`, aucun actif, la clé du faux
/// Carnet `address` au trousseau ; et leurs connecteurs d'extension, aucun
/// encore, dont la sortie d'erreur irait sous `journals`.
fn shown(examples: &Path, address: &str, journals: &Path, runtime: &Runtime) -> (Tabs, Outlets) {
    let outlets = Outlets::new(&[], journals);
    let buffer = Fake::new(|_, _| Ok(serde_json::Value::Null));
    let handle = runtime.handle().clone();
    let relay = Relay::new(handle, Arc::new(buffer), Arc::new(Nobody), || NOW);
    let relay = relay.with_outlets(&outlets);
    let mut pages = pages(relay, BufferKeys::default(), Box::new(Jar::default()));
    pages.extensions = Catalog::new(examples.to_path_buf(), Trust::default());
    let keyring = Memory::default();
    keyring.put(
        "connector:ext-carnet",
        &format!(r#"{{"keys":["jeton-7@{address}"]}}"#),
    );
    let vault = Vault::new(Arc::new(keyring), Box::new(Jar::default()));
    pages.analytics.unlock(vault);
    (Tabs::new(TabsConfig::default(), pages), outlets)
}

/// Dessine jusqu'à ce que `done` le dise, dix secondes au plus : Python
/// et son SDK se chargent lentement sur un poste occupé.
fn until(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..1_000 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Coche ou décoche l'exemple dans Réglages, clique Recharger, et fait ce
/// que l'hôte fait de la demande : les connecteurs refaits, puis
/// rebranchés à Diffusion.
fn toggle_and_reload(harness: &mut Harness<'_, Tabs>, outlets: &mut Outlets) -> TestResult {
    harness.get_by_label("Réglages").click();
    harness.run();
    // La carte des extensions est au bas de la page, sous le pli. La
    // galerie montre aussi « Carnet 0.1.0 » : la case se prend par son
    // rôle. Cocher ouvre la question d'activation (SV-511) ; décocher non.
    harness
        .get_by_role_and_label(Role::CheckBox, BOX)
        .scroll_to_me();
    harness.run();
    harness.get_by_role_and_label(Role::CheckBox, BOX).click();
    harness.run();
    for label in ["Activer", RELOAD] {
        if harness.query_by_label(label).is_some() {
            harness.get_by_label(label).scroll_to_me();
            harness.run();
            harness.get_by_label(label).click();
            harness.run();
        }
    }
    let actives = harness
        .state_mut()
        .take_reload()
        .ok_or("Recharger sans demande")?;
    outlets.refit(&actives);
    harness.state_mut().replug(outlets);
    harness.run();
    Ok(())
}

/// Vrai si Diffusion › Connexions montre la carte des clés de Carnet.
fn in_connections(harness: &mut Harness<'_, Tabs>) -> Result<bool, &'static str> {
    // Réglages range aussi un onglet « Diffusion » : celui du rail vient
    // en premier.
    let rail = harness.query_all_by_label("Diffusion").next();
    rail.ok_or("Diffusion absent du rail")?.click();
    harness.run();
    harness.get_by_label("Connexions").click();
    harness.run();
    Ok(count(harness, CARD) == 1)
}

/// Les requêtes que le faux Carnet a reçues avec la clé du trousseau.
fn keyed(seen: &Seen) -> usize {
    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
    seen.iter()
        .filter(|(.., token, _)| token == "Bearer jeton-7")
        .count()
}

/// Les processus de l'exemple encore en vie, enfants de l'épreuve, lus
/// dans `/proc` ; un processus tué mais pas encore ramassé ne compte pas.
#[cfg(target_os = "linux")]
fn alive(examples: &Path) -> Option<usize> {
    let dir = examples.join("carnet").canonicalize().ok();
    let me = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").ok()?.flatten();
    let living = entries.filter(|entry| {
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        // « pid (nom) état ppid … » : le nom peut porter des espaces.
        let rest = stat.rsplit_once(") ").map_or("", |(_, rest)| rest);
        let mut fields = rest.split_whitespace();
        let (state, parent) = (fields.next(), fields.next());
        let cwd = std::fs::read_link(entry.path().join("cwd")).ok();
        state != Some("Z") && parent == Some(me.as_str()) && cwd == dir
    });
    Some(living.count())
}

/// Ailleurs, l'épreuve s'en remet au refus du connecteur désactivé.
#[cfg(not(target_os = "linux"))]
fn alive(_examples: &Path) -> Option<usize> {
    None
}

/// Attend que `alive` dise `wanted`, cinq secondes au plus : le processus
/// tué meurt sur le runtime, pas dans l'appel qui le lâche.
fn settle(examples: &Path, wanted: impl Fn(usize) -> bool) -> Option<usize> {
    for _ in 0..500 {
        let living = alive(examples)?;
        if wanted(living) {
            return Some(living);
        }
        thread::sleep(Duration::from_millis(10));
    }
    alive(examples)
}

/// LE CRITÈRE : activé puis Recharger, le connecteur de Carnet paraît
/// dans Réglages › Comptes et Diffusion › Connexions, et sa clé, lue au
/// trousseau sous `connector:ext-carnet`, joint le faux service ;
/// désactivé puis Recharger, il disparaît des deux, et son processus ne
/// répond plus.
///
/// Les mutations qu'elle tue : un registre copié une fois pour toutes,
/// qui attend la prochaine ouverture de la fenêtre ; les clés d'un
/// connecteur neuf jamais lues ; un connecteur désactivé laissé branché,
/// ou son processus laissé en vie.
#[test]
fn reload_plugs_an_activated_connector_and_unplugs_a_deactivated_one() -> TestResult {
    let Some(examples) = examples() else {
        return Ok(());
    };
    let (address, seen) = fake_carnet()?;
    let journals = std::env::temp_dir().join(format!("svarog-rebrancher-{}", std::process::id()));
    let runtime = runtime()?;
    let (tabs, mut outlets) = shown(&examples, &address, &journals, &runtime);
    let mut harness = harness(tabs);
    assert!(!in_connections(&mut harness)?, "aucun connecteur avant");
    toggle_and_reload(&mut harness, &mut outlets)?;
    assert_eq!(count(&harness, LISTED), 1, "listé dans Réglages › Comptes");
    assert!(in_connections(&mut harness)?, "carte dans Connexions");
    harness.get_by_label("Vue d'ensemble").click();
    until(&mut harness, |_| keyed(&seen) > 0);
    assert!(keyed(&seen) > 0, "la clé du trousseau joint le faux Carnet");
    if let Some(living) = settle(&examples, |living| living > 0) {
        assert_eq!(living, 1, "le processus du connecteur tourne");
    }
    let plugged: Arc<dyn Connector> = outlets.connectors().next().ok_or("connecteur absent")?;
    toggle_and_reload(&mut harness, &mut outlets)?;
    assert_eq!(count(&harness, LISTED), 0, "retiré de Réglages › Comptes");
    assert!(!in_connections(&mut harness)?, "retiré de Connexions");
    if let Some(living) = settle(&examples, |living| living == 0) {
        assert_eq!(living, 0, "le processus du connecteur est arrêté");
    }
    let heard = keyed(&seen);
    let key = SecretString::new(format!("jeton-7@{address}"));
    let after = runtime.block_on(plugged.roster(&key));
    assert!(after.is_err(), "le connecteur désactivé ne répond plus");
    assert_eq!(keyed(&seen), heard, "aucun processus relancé");
    // Le journal de l'extension n'a plus rien à dire ; absent, rien à retirer.
    let _ = std::fs::remove_dir_all(&journals);
    Ok(())
}
