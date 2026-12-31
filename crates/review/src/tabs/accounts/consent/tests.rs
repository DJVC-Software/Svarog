//! La confirmation du premier envoi par une extension.

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_platform::secret::SecretString;

use super::{CONFIRM, Consent, question};
use crate::buffer::Account;
use crate::connector::tests::proof::account;
use crate::connector::{Call, Card, Connector, Connectors, Keychain, Roster};
use crate::publish::Sending;
use crate::publish::tests::site;

/// Un connecteur nommé `id`, qui ne sait rien faire : seule sa fiche
/// compte ici.
struct Named(&'static str);

impl Connector for Named {
    fn card(&self) -> Card {
        Card {
            id: self.0.to_owned(),
            name: format!("Service {}", self.0),
            ..Card::default()
        }
    }

    fn roster<'a>(&'a self, _key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async { Ok(Roster::default()) })
    }
}

fn on(connector: &str, id: &str) -> Account {
    Account {
        connector: connector.into(),
        ..account(id, id, "mastodon")
    }
}

fn sending(accounts: Vec<Account>) -> Sending {
    Sending {
        request: crate::publish::Request::default(),
        accounts,
        keys: Keychain::default(),
        site: site(),
    }
}

fn connectors() -> Connectors {
    let mut connectors = Connectors::default();
    connectors.plug(Arc::new(Named("buffer")));
    connectors.plug(Arc::new(Named("ext-carnet")));
    connectors
}

/// LE CRITÈRE : un post qui partirait par une extension attend une
/// confirmation, une fois par extension ; un post par un connecteur
/// natif part sans elle.
///
/// Les mutations qu'il tue : un premier envoi par une extension sans
/// confirmation ; une confirmation redemandée à chaque post ; une
/// confirmation demandée pour Buffer.
#[test]
fn a_first_post_through_an_extension_waits_for_a_confirmation_once() {
    let connectors = connectors();
    let mut consent = Consent::default();
    assert!(!consent.holds(&sending(vec![on("buffer", "a")]), &connectors));
    let mixed = sending(vec![
        on("ext-carnet", "b"),
        on("buffer", "a"),
        on("ext-carnet", "c"),
    ]);
    assert!(consent.holds(&mixed, &connectors));
    assert_eq!(
        consent.asking,
        [("Service ext-carnet".to_owned(), "ext-carnet".to_owned())]
    );
    consent.confirmed.insert("ext-carnet".into());
    assert!(!consent.holds(&mixed, &connectors));
}

/// LE CRITÈRE : la demande nomme l'extension, et son bouton la confirme.
#[test]
fn the_question_names_the_extension_and_its_button_confirms() {
    let mut consent = Consent::default();
    let held = consent.holds(&sending(vec![on("ext-carnet", "b")]), &connectors());
    assert!(held);
    let mut harness = Harness::new_ui_state(
        |ui, (consent, said): &mut (Consent, bool)| *said |= question(ui, consent),
        (consent, false),
    );
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Service ext-carnet")
            .is_some()
    );
    harness.get_by_label(CONFIRM).click();
    harness.run();
    let (consent, said) = harness.state();
    assert!(*said);
    assert!(!consent.waiting());
    assert!(consent.confirmed.contains("ext-carnet"));
}
