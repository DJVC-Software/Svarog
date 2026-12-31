//! Les connecteurs vus de la fenêtre (SV-495) : les clés au trousseau,
//! la migration de l'ancien fichier, Réglages › Comptes, et Diffusion sur
//! le connecteur d'épreuve seul, sans réseau.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::analytics::two_accounts;
use super::memo::Jar;
use super::{NOW, Nobody, TestResult, count, harness, pages, runtime};
use crate::buffer::tests::post;
use crate::buffer::{BufferKeys, Relay};
use crate::connector::Capability;
use crate::connector::Vault;
use crate::connector::tests::proof::{Proof, World, account};
use crate::provider::tests::keyring::Memory;
use crate::tabs::{Tabs, TabsConfig};

type Shown = (Harness<'static, Tabs>, tokio::runtime::Runtime);

/// Les onglets sur le faux Buffer et, s'il est donné, le connecteur
/// d'épreuve ; les clés au trousseau `keyring`, l'ancien fichier `old`.
fn shown(
    proof: Option<&Proof>,
    keyring: &Memory,
    old: &Jar,
) -> Result<Shown, Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let mut relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(two_accounts()),
        Arc::new(Nobody),
        || NOW,
    );
    if let Some(proof) = proof {
        relay.plug(Arc::new(proof.clone()));
    }
    let mut pages = pages(relay, BufferKeys::default(), Box::new(Jar::default()));
    let vault = Vault::new(Arc::new(keyring.clone()), Box::new(old.clone()));
    pages.analytics.unlock(vault);
    let harness = harness(Tabs::new(TabsConfig::default(), pages));
    Ok((harness, runtime))
}

/// Dessine jusqu'à ce que `done` le dise, deux secondes au plus.
fn until(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..200 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Vrai quand rien ne court plus : ni le trousseau, ni une relève.
fn calm(harness: &Harness<'_, Tabs>) -> bool {
    [
        "Lecture du trousseau…",
        "Relève en cours…",
        "Lecture en cours…",
    ]
    .iter()
    .all(|label| harness.query_by_label(label).is_none())
}

/// Le monde d'épreuve : un compte Bluesky et deux posts.
fn sky() -> Proof {
    Proof::new(World {
        accounts: vec![account("e-sky", "djvc.bsky.social", "bluesky")],
        posts: vec![post("e-sky", NOW - 86_400, 321.0, 12.0)],
        ..World::default()
    })
}

#[test]
fn a_key_pasted_in_connections_goes_to_the_keyring_and_is_never_shown() -> TestResult {
    let keyring = Memory::default();
    let (mut harness, _runtime) = shown(None, &keyring, &Jar::default())?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Connexions").click();
    until(&mut harness, calm);
    // Le premier champ masqué : la clé du PC du site Svarog suit.
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .next()
        .ok_or("champ de clé absent")?;
    field.focus();
    field.type_text("cle-secrete-42");
    harness.run();
    harness.get_by_label("Ajouter la clé").click();
    let kept = || keyring.get("connector:buffer").unwrap_or_default();
    until(&mut harness, |_| kept().contains("cle-secrete-42"));
    assert!(kept().contains("cle-secrete-42"));
    assert!(harness.query_by_label_contains("cle-secrete-42").is_none());
    assert_eq!(count(&harness, "Clé 1"), 1);
    harness.get_by_label("Retirer la clé 1").click();
    until(&mut harness, |_| keyring.get("connector:buffer").is_none());
    assert_eq!(
        keyring.get("connector:buffer"),
        None,
        "oubliée du trousseau"
    );
    Ok(())
}

#[test]
fn the_keys_of_the_old_file_move_to_the_keyring_and_the_figures_follow() -> TestResult {
    let (keyring, old) = (Memory::default(), Jar::default());
    old.set(br#"{"keys":["cle-ancienne"]}"#);
    let (mut harness, _runtime) = shown(None, &keyring, &old)?;
    harness.get_by_label("Diffusion").click();
    until(&mut harness, |harness| {
        calm(harness) && harness.query_all_by_label("Vues").next().is_some()
    });
    assert!(old.bytes().is_empty(), "le fichier ne porte plus la clé");
    let kept = keyring.get("connector:buffer").unwrap_or_default();
    assert!(kept.contains("cle-ancienne"));
    assert!(harness.query_by_label("Aucune clé Buffer").is_none());
    Ok(())
}

#[test]
fn settings_list_each_connector_with_its_state_and_grey_what_it_cannot_do() -> TestResult {
    let mut proof = sky();
    proof.lacks = vec![(Capability::Delete, "Épreuve ne supprime rien".into())];
    let keyring = Memory::default();
    keyring.put("connector:buffer", r#"{"keys":["cle"]}"#);
    keyring.put("connector:epreuve", r#"{"keys":["refusee"]}"#);
    let (mut harness, _runtime) = shown(Some(&proof), &keyring, &Jar::default())?;
    harness.get_by_label("Diffusion").click();
    until(&mut harness, calm);
    harness.get_by_label("Réglages").click();
    harness.run();
    for label in ["Buffer", "Épreuve", "Relié", "Clé refusée"] {
        assert_eq!(count(&harness, label), 1, "{label}");
    }
    assert!(
        harness
            .query_by_label("Supprimer : Épreuve ne supprime rien")
            .is_some()
    );
    let reason = "Chiffres des comptes : l'API de Buffer ne rend pas les abonnés d'un compte";
    assert!(harness.query_by_label(reason).is_some());
    let greyed: Vec<bool> = harness
        .query_all_by_label("Supprimer")
        .map(|node| node.accesskit_node().is_disabled())
        .collect();
    assert_eq!(greyed, [false, true], "Buffer supprime, l'épreuve non");
    Ok(())
}

#[test]
fn broadcast_runs_on_the_proof_connector_alone_without_network() -> TestResult {
    let proof = sky();
    let keyring = Memory::default();
    keyring.put("connector:epreuve", r#"{"keys":["p1"]}"#);
    let (mut harness, _runtime) = shown(Some(&proof), &keyring, &Jar::default())?;
    harness.get_by_label("Diffusion").click();
    until(&mut harness, |harness| {
        calm(harness) && harness.query_all_by_label("Vues").next().is_some()
    });
    assert!(harness.query_by_label("Aucune clé Buffer").is_none());
    assert!(
        harness
            .query_all_by_label_contains("djvc.bsky.social")
            .next()
            .is_some()
    );
    assert!(proof.seen().calls.contains(&"harvest".to_owned()));
    harness.get_by_label("Publier").click();
    until(&mut harness, calm);
    assert!(
        harness
            .query_all_by_label_contains("djvc.bsky.social")
            .next()
            .is_some()
    );
    Ok(())
}

/// L'empreinte qu'un cache d'avant SV-495 porte pour les clés Buffer
/// `keys`, calculée comme alors.
fn old_fingerprint(keys: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"svarog-diffusion");
    for key in keys {
        hasher.update(b"\n");
        hasher.update(key.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .fold(String::new(), |hex, byte| hex + &format!("{byte:02x}"))
}

#[test]
fn a_cache_written_before_the_connectors_is_still_read() -> TestResult {
    let cache = Jar::default();
    let written = serde_json::json!({
        "version": 1,
        "keys": old_fingerprint(&["cle"]),
        "survey": { "at": NOW, "accounts": [{ "id": "vieux", "name": "vieux-compte",
            "network": "tiktok", "disconnected": false, "pack": "moi", "key": 0 }],
            "posts": [{ "account": "vieux", "at": NOW - 86_400, "harvest": { "posts": 1,
            "views": 42.0, "reactions": 1.0, "comments": 0.0, "shares": 0.0, "saves": 0.0 } }] },
    });
    cache.set(written.to_string().as_bytes());
    let runtime = runtime()?;
    // Un Buffer qui refuse tout : ce qui se montre vient du cache.
    let refusing =
        crate::buffer::tests::Fake::new(|_, _| Err(crate::buffer::BufferError::KeyRefused));
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(refusing),
        Arc::new(Nobody),
        || NOW,
    );
    let mut keys = BufferKeys::default();
    keys.add("cle")?;
    let mut harness = harness(Tabs::new(
        TabsConfig::default(),
        pages(relay, keys, Box::new(cache)),
    ));
    harness.get_by_label("Diffusion").click();
    until(&mut harness, calm);
    let shown = harness.query_all_by_label_contains("vieux-compte").next();
    assert!(shown.is_some());
    Ok(())
}
