//! La fiche d'un connecteur, et ce que le port répond de ce qu'il ne sait
//! pas faire.

use svarog_platform::secret::SecretString;

use super::proof::Proof;
use crate::buffer::BufferError;
use crate::connector::{Capability, Connector, ConnectorError, Fault};

/// Un connecteur qui ne sait que lister ses comptes : tout le reste est
/// la réponse du port.
struct Bare;

impl Connector for Bare {
    fn card(&self) -> crate::connector::Card {
        let mut card = Proof::default().card();
        card.name = "Nu".into();
        card
    }

    fn roster<'a>(
        &'a self,
        _key: &'a SecretString,
    ) -> crate::connector::Call<'a, crate::connector::Roster> {
        Box::pin(async { Ok(crate::connector::Roster::default()) })
    }
}

#[tokio::test]
async fn what_a_connector_does_not_implement_is_unsupported_and_says_so() {
    let key = SecretString::new("k");
    let deleted = Bare.delete(&key, "p").await;
    let error = deleted.err();
    assert_eq!(
        error.as_ref().map(|error| &error.fault),
        Some(&Fault::Unsupported(Capability::Delete))
    );
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("Nu ne sait pas supprimer un post")
    );
}

#[test]
fn a_missing_capability_gives_its_reason_or_says_it_is_undeclared() {
    let proof = Proof {
        lacks: vec![(Capability::Schedule, "pas de créneau".into())],
        ..Proof::default()
    };
    let mut card = proof.card();
    assert!(card.can(Capability::Publish));
    assert_eq!(card.lack(Capability::Publish), None);
    assert_eq!(
        card.lack(Capability::Schedule).as_deref(),
        Some("pas de créneau")
    );
    card.can
        .retain(|capability| *capability != Capability::Delete);
    assert_eq!(
        card.lack(Capability::Delete).as_deref(),
        Some("Épreuve ne le déclare pas")
    );
}

#[test]
fn a_buffer_error_keeps_its_message_once_typed() {
    let typed = |error: BufferError| {
        let said = error.to_string();
        let typed = ConnectorError::from(error);
        (said, typed.to_string(), typed.fault)
    };
    let (said, told, fault) = typed(BufferError::KeyRefused);
    assert_eq!((told, fault), (said, Fault::KeyRefused));
    let (said, told, fault) = typed(BufferError::Throttled);
    assert_eq!((told, fault), (said, Fault::Throttled));
    let (said, told, _) = typed(BufferError::Unreachable("délai".into()));
    assert_eq!(told, said);
    let (said, told, _) = typed(BufferError::Refused("non".into()));
    assert_eq!(told, said);
}
