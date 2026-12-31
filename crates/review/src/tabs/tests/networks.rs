//! Les réseaux ouverts vus de la fenêtre (SV-497) : Mastodon et `YouTube`
//! dans Réglages › Comptes avec leurs capacités, les réseaux fermés avec
//! leur raison, la clé Mastodon collée au trousseau, et le consentement
//! `YouTube` lancé depuis Connexions. Aucune requête ne quitte le poste :
//! la seule clé collée vise un port fermé du poste.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::analytics::two_accounts;
use super::memo::Jar;
use super::{NOW, Nobody, TestResult, count, harness, pages, runtime};
use crate::buffer::{BufferKeys, Relay};
use crate::connector::Vault;
use crate::provider::tests::keyring::Memory;
use crate::tabs::{Tabs, TabsConfig};
use crate::web::Web;

type Shown = (Harness<'static, Tabs>, tokio::runtime::Runtime);

/// Les onglets sur le faux Buffer et les réseaux ouverts, les clés au
/// trousseau `keyring`.
pub(super) fn shown(keyring: &Memory) -> Result<Shown, Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(two_accounts()),
        Arc::new(Nobody),
        || NOW,
    )
    .with_networks(Arc::new(Web::new()));
    let mut pages = pages(relay, BufferKeys::default(), Box::new(Jar::default()));
    pages.analytics.unlock(Vault::new(
        Arc::new(keyring.clone()),
        Box::new(Jar::default()),
    ));
    Ok((harness(Tabs::new(TabsConfig::default(), pages)), runtime))
}

/// Dessine jusqu'à ce que `done` le dise, deux secondes au plus.
pub(super) fn until(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..200 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Vrai quand le trousseau est lu.
pub(super) fn opened(harness: &Harness<'_, Tabs>) -> bool {
    harness.query_by_label("Lecture du trousseau…").is_none()
}

#[test]
fn settings_show_mastodon_and_youtube_and_why_the_closed_networks_go_through_a_service()
-> TestResult {
    let (mut harness, _runtime) = shown(&Memory::default())?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Réglages").click();
    until(&mut harness, opened);
    for label in ["Mastodon", "YouTube"] {
        assert_eq!(count(&harness, label), 1, "{label}");
    }
    assert_eq!(
        count(&harness, "Programmer"),
        6,
        "Buffer, Mastodon, YouTube, Zernio, Upload-Post et Ayrshare programment"
    );
    for network in [
        "TikTok",
        "Instagram",
        "Facebook",
        "Threads",
        "LinkedIn",
        "X",
        "Pinterest",
    ] {
        assert_eq!(count(&harness, network), 1, "{network}");
    }
    let x = "passe par un service : chaque post envoyé par l'API est facturé à l'usage";
    assert!(harness.query_by_label(x).is_some());
    Ok(())
}

#[test]
fn a_mastodon_token_goes_to_the_keyring_under_its_connector() -> TestResult {
    let keyring = Memory::default();
    let (mut harness, _runtime) = shown(&keyring)?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Connexions").click();
    until(&mut harness, opened);
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .find(|field| {
            field
                .accesskit_node()
                .placeholder()
                .is_some_and(|hint| hint.starts_with("jeton@instance"))
        })
        .ok_or("champ du jeton Mastodon absent")?;
    field.focus();
    field.type_text("jeton-42@http://127.0.0.1:9");
    harness.run();
    let add = harness
        .query_all_by_label("Ajouter la clé")
        .nth(1)
        .ok_or("bouton absent")?;
    add.click();
    let kept = || keyring.get("connector:mastodon").unwrap_or_default();
    until(&mut harness, |_| kept().contains("jeton-42"));
    assert!(kept().contains("jeton-42@http://127.0.0.1:9"));
    assert!(keyring.get("connector:buffer").is_none());
    assert!(harness.query_by_label_contains("jeton-42").is_none());
    Ok(())
}

#[test]
fn the_youtube_card_asks_for_a_consent_rather_than_a_key() -> TestResult {
    let (mut harness, _runtime) = shown(&Memory::default())?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Connexions").click();
    until(&mut harness, opened);
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .find(|field| {
            field
                .accesskit_node()
                .placeholder()
                .is_some_and(|hint| hint.starts_with("identifiant client"))
        })
        .ok_or("champ de l'identifiant client absent")?;
    field.focus();
    field.type_text("123-abc.apps.googleusercontent.com:GOCSPX-s");
    harness.run();
    harness.get_by_label("Me connecter à YouTube").click();
    until(&mut harness, |harness| {
        harness
            .query_by_label("J'attends ton accord dans le navigateur…")
            .is_some()
    });
    assert!(
        harness
            .query_by_label("J'attends ton accord dans le navigateur…")
            .is_some()
    );
    Ok(())
}
