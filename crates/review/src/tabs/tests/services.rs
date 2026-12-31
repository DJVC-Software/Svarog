//! Les services de programmation vus de la fenêtre (SV-496) : Zernio,
//! Upload-Post et Ayrshare dans Réglages › Comptes avec leurs capacités,
//! les services sans API ouverte avec leur raison, et une clé de service
//! collée au trousseau sous son connecteur. Aucune requête ne quitte le
//! poste : aucune clé collée n'est relevée ici.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};

use super::networks::{opened, shown, until};
use super::{TestResult, count};
use crate::provider::tests::keyring::Memory;

#[test]
fn settings_show_the_services_with_a_connector_and_why_the_others_have_none() -> TestResult {
    let (mut harness, _runtime) = shown(&Memory::default())?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Réglages").click();
    until(&mut harness, opened);
    for name in ["Zernio", "Upload-Post", "Ayrshare"] {
        assert_eq!(count(&harness, name), 1, "{name}");
    }
    for name in [
        "Metricool",
        "Publer",
        "Hootsuite",
        "Sprout Social",
        "Later",
        "SocialBee",
    ] {
        assert_eq!(count(&harness, name), 1, "{name}");
    }
    let hootsuite =
        "sans connecteur : son API demande un compte développeur approuvé et une app OAuth";
    assert!(harness.query_by_label(hootsuite).is_some());
    Ok(())
}

#[test]
fn a_zernio_key_goes_to_the_keyring_under_its_connector() -> TestResult {
    let keyring = Memory::default();
    let (mut harness, _runtime) = shown(&keyring)?;
    harness.get_by_label("Diffusion").click();
    harness.run();
    harness.get_by_label("Connexions").click();
    until(&mut harness, opened);
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .find(|field| field.accesskit_node().placeholder() == Some("Clé d'API Zernio"))
        .ok_or("champ de la clé Zernio absent")?;
    field.focus();
    field.type_text("sk_epreuve");
    harness.run();
    let add = harness
        .query_all_by_label("Ajouter la clé")
        .find(|button| !button.accesskit_node().is_disabled())
        .ok_or("bouton actif absent")?;
    add.click();
    let kept = || keyring.get("connector:zernio").unwrap_or_default();
    until(&mut harness, |_| kept().contains("sk_epreuve"));
    assert!(kept().contains("sk_epreuve"));
    assert!(keyring.get("connector:uploadpost").is_none());
    assert!(keyring.get("connector:ayrshare").is_none());
    Ok(())
}
