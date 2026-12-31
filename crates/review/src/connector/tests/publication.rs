//! Publier par un connecteur qui n'est pas Buffer : le post part par le
//! sien, avec sa clé ; ce qu'il ne sait pas faire est refusé d'avance.

use std::path::PathBuf;
use std::sync::Arc;

use super::proof::{PROOF, Proof, World, account};
use crate::buffer::Account;
use crate::connector::{Capability, Connectors, Keychain};
use crate::publish::tests::{FakeSite, site};
use crate::publish::{Kind, Request, Sending, send};

/// Un compte d'épreuve, à la clé de rang `key`.
fn on(id: &str, key: usize) -> Account {
    Account {
        connector: PROOF.into(),
        key,
        ..account(id, id, "bluesky")
    }
}

/// La publication de `caption` sur `accounts`, à `when`.
fn sending(accounts: Vec<Account>, when: Option<i64>) -> Sending {
    let mut keys = Keychain::default();
    for key in ["p1", "p2"] {
        let _added = keys.of_mut(PROOF).add(key);
    }
    Sending {
        request: Request {
            channels: accounts.iter().map(|account| account.id.clone()).collect(),
            files: vec![PathBuf::from("photo.png")],
            kind: Kind::Post,
            caption: "Bonjour".into(),
            when,
            ai: false,
        },
        accounts,
        keys,
        site: site(),
    }
}

fn plugged(proof: &Proof) -> Connectors {
    let mut connectors = Connectors::default();
    connectors.plug(Arc::new(proof.clone()));
    connectors
}

#[tokio::test]
async fn a_post_goes_through_the_connector_of_its_account_with_its_key() {
    let proof = Proof::new(World::default());
    let accounts = vec![on("a", 0), on("b", 1)];
    let sent = send(
        plugged(&proof),
        Arc::new(FakeSite),
        sending(accounts, Some(1_900_000_000)),
    )
    .await;
    assert_eq!(
        (sent.created, sent.refusals.len()),
        (2, 0),
        "{:?}",
        sent.refusals
    );
    assert_eq!(sent.posts, ["epreuve-a", "epreuve-b"]);
    let published = proof.seen().published;
    assert_eq!(
        published[1],
        (
            "p2".into(),
            "b".into(),
            "Bonjour".into(),
            Some(1_900_000_000)
        )
    );
}

#[tokio::test]
async fn a_connector_that_cannot_schedule_is_refused_before_any_call() {
    let mut proof = Proof::new(World::default());
    proof.lacks = vec![(
        Capability::Schedule,
        "Épreuve publie seulement tout de suite".into(),
    )];
    let sent = send(
        plugged(&proof),
        Arc::new(FakeSite),
        sending(vec![on("a", 0)], Some(1_900_000_000)),
    )
    .await;
    assert_eq!(
        sent.refusals,
        ["a : Épreuve publie seulement tout de suite"]
    );
    assert!(proof.seen().calls.is_empty());
    let now = send(
        plugged(&proof),
        Arc::new(FakeSite),
        sending(vec![on("a", 0)], None),
    )
    .await;
    assert_eq!(now.created, 1, "tout de suite, il sait");
}

#[tokio::test]
async fn an_account_of_an_unplugged_connector_or_a_removed_key_is_refused() {
    let proof = Proof::new(World::default());
    let gone = Account {
        connector: "disparu".into(),
        ..on("x", 0)
    };
    let sent = send(
        plugged(&proof),
        Arc::new(FakeSite),
        sending(vec![gone, on("c", 5)], None),
    )
    .await;
    assert_eq!(
        sent.refusals,
        [
            "x : son connecteur n'est plus branché",
            "c : sa clé Épreuve a été retirée"
        ]
    );
}

#[tokio::test]
async fn a_connector_that_sends_the_files_itself_needs_no_site() {
    let mut proof = Proof::new(World::default());
    let unset = || Sending {
        site: crate::publish::SiteConfig::default(),
        ..sending(vec![on("a", 0)], None)
    };
    let refused = send(plugged(&proof), Arc::new(FakeSite), unset()).await;
    assert_eq!(refused.created, 0, "sans site réglé, le dépôt refuse");
    proof.reads = true;
    let sent = send(plugged(&proof), Arc::new(FakeSite), unset()).await;
    assert_eq!(
        (sent.created, sent.refusals.len()),
        (1, 0),
        "{:?}",
        sent.refusals
    );
}
