//! La section Fournisseurs menée comme l'utilisateur : brancher une clé,
//! l'essayer, confirmer le premier envoi.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::keyring::Memory;
use super::web::{Answer, Seen, Web};
use super::{TestResult, runtime};
use crate::client::Wake;
use crate::provider::book::Book;
use crate::provider::desk::{Providers, Setup};
use crate::provider::http::Endpoints;

const KEY: &str = "cle-de-test-9012";

struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

fn models(_: &Seen) -> Answer {
    let body = json!({ "data": [{ "id": "claude-neuf" }] });
    (200, "application/json", body.to_string().into_bytes())
}

fn harness(providers: Providers) -> Harness<'static, Providers> {
    Harness::builder()
        .with_size(egui::vec2(800.0, 1400.0))
        .build_ui_state(
            |ui, providers: &mut Providers| {
                egui::ScrollArea::vertical().show(ui, |ui| providers.settings(ui));
                providers.consent(ui.ctx());
            },
            providers,
        )
}

/// Mène la fenêtre jusqu'à ce que `ready` le dise.
fn until(
    harness: &mut Harness<'_, Providers>,
    ready: impl Fn(&Harness<'_, Providers>) -> bool,
) -> TestResult {
    let start = Instant::now();
    while !ready(harness) {
        if start.elapsed() > Duration::from_secs(5) {
            return Err("la fenêtre n'y arrive pas".into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.run();
    }
    Ok(())
}

/// Ouvre le champ de la première carte, et y colle la clé.
fn paste(harness: &mut Harness<'_, Providers>) -> TestResult {
    let plug = harness
        .get_all_by_label("Brancher")
        .next()
        .ok_or("aucun Brancher")?;
    plug.click();
    harness.run();
    // Le premier champ masqué est celui de la carte ; le second, le jeton
    // d'un serveur MCP à ajouter.
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .next()
        .ok_or("aucun champ de clé")?;
    field.focus();
    field.type_text(KEY);
    harness.run();
    Ok(())
}

/// LE CRITÈRE : on branche, on essaie, on confirme le premier envoi ; la
/// carte dit « Branchée », et la clé ne se montre nulle part.
#[test]
fn a_key_is_plugged_tried_and_its_first_send_confirmed() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, models)?;
    let keyring = Memory::default();
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: web.base.clone(),
            ..Endpoints::default()
        },
        work: std::env::temp_dir(),
        local: None,
    };
    let providers = Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring.clone()),
        Arc::new(Asleep),
        (Book::default(), setup),
    );
    let mut harness = harness(providers);
    harness.run();
    paste(&mut harness)?;
    harness.get_by_label("Garder au trousseau").click();
    until(&mut harness, |harness| {
        harness.query_by_label("Essayer").is_some()
    })?;
    assert_eq!(keyring.get("anthropic").as_deref(), Some(KEY));
    harness.get_by_label("Essayer").click();
    until(&mut harness, |harness| {
        harness.query_by_label("Envoyer").is_some()
    })?;
    assert!(web.seen().is_empty(), "parti avant la confirmation");
    harness.get_by_label("Envoyer").click();
    until(&mut harness, |harness| {
        harness.query_by_label("Branchée").is_some()
    })?;
    assert!(harness.query_by_label_contains("1 modèles").is_some());
    assert!(harness.query_by_label_contains(KEY).is_none());
    Ok(())
}

#[test]
fn a_missing_keyring_is_said_on_the_page() -> TestResult {
    let runtime = runtime()?;
    let keyring = Memory {
        absent: Some("secret-tool absent du PATH".into()),
        ..Memory::default()
    };
    let setup = Setup {
        endpoints: Endpoints::default(),
        work: std::env::temp_dir(),
        local: None,
    };
    let providers = Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring),
        Arc::new(Asleep),
        (Book::default(), setup),
    );
    let mut harness = harness(providers);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Trousseau du système introuvable : secret-tool absent")
            .is_some()
    );
    assert!(harness.query_by_label_contains("aucun fichier").is_some());
    Ok(())
}
