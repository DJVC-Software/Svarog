//! La relève et le bureau sur plusieurs connecteurs : Buffer sur son faux
//! GraphQL, le connecteur d'épreuve en mémoire.

use std::sync::Arc;

use super::proof::{PROOF, Proof, World, account};
use crate::buffer::tests::{Fake, chain, connectors, post, world};
use crate::connector::{self, Capability, Connectors, Keychain};
use crate::publish::Queued;

const NOW: i64 = 1_800_000_000;
const DAY: i64 = 86_400;

/// Buffer, qui voit `djvc` sur `TikTok` et `ailleurs` sur Instagram, puis
/// `proof`.
fn both(proof: &Proof) -> Connectors {
    let buffer = Fake::new(world(
        &[("djvc", "tiktok"), ("ailleurs", "instagram")],
        &[
            ("djvc", NOW - DAY, 100.0, 5.0),
            ("ailleurs", NOW - DAY, 7.0, 1.0),
        ],
    ));
    let mut connectors = connectors(Arc::new(buffer));
    connectors.plug(Arc::new(proof.clone()));
    connectors
}

/// Une clé Buffer et les clés d'épreuve `proof`.
fn keys(proof: &[&str]) -> Keychain {
    let mut keys = chain(&["k1"]);
    for key in proof {
        let _added = keys.of_mut(PROOF).add(key);
    }
    keys
}

/// Le monde d'épreuve : `@DJVC` sur `TikTok`, comme Buffer le voit, et un
/// compte Bluesky que Buffer ne voit pas.
fn proof_world() -> World {
    World {
        accounts: vec![
            account("e-djvc", "@DJVC", "tiktok"),
            account("e-sky", "djvc.bsky.social", "bluesky"),
        ],
        posts: vec![
            post("e-djvc", NOW - DAY, 100.0, 5.0),
            post("e-sky", NOW - 2 * DAY, 3.0, 0.0),
        ],
        followers: 1_234.0,
        ..World::default()
    }
}

#[tokio::test]
async fn two_connectors_are_surveyed_together_and_a_shared_account_appears_once() {
    let proof = Proof::new(proof_world());
    let survey = connector::survey(both(&proof), keys(&["p1"]), (NOW - 30 * DAY, NOW)).await;
    assert!(survey.failures.is_empty(), "{:?}", survey.failures);
    let seen: Vec<(&str, &str)> = survey
        .accounts
        .iter()
        .map(|account| (account.connector.as_str(), account.id.as_str()))
        .collect();
    // L'épreuve sait plus que Buffer : son `@DJVC` reste, celui de Buffer part.
    assert_eq!(
        seen,
        [("buffer", "ailleurs"), (PROOF, "e-djvc"), (PROOF, "e-sky")]
    );
    let posts: Vec<&str> = survey
        .posts
        .iter()
        .map(|post| post.account.as_str())
        .collect();
    assert_eq!(
        posts,
        ["ailleurs", "e-djvc", "e-sky"],
        "le post de djvc ne compte qu'une fois"
    );
    assert_eq!(survey.accounts[1].pack, "p1@epreuve.test");
    assert_eq!(survey.accounts[1].followers, Some(1_234.0));
}

#[tokio::test]
async fn at_equal_skill_the_first_connector_keeps_the_shared_account() {
    let mut proof = Proof::new(proof_world());
    proof.lacks = vec![(Capability::AccountFigures, "pas d'abonnés".into())];
    let survey = connector::survey(both(&proof), keys(&["p1"]), (NOW - 30 * DAY, NOW)).await;
    let ids: Vec<&str> = survey
        .accounts
        .iter()
        .map(|account| account.id.as_str())
        .collect();
    assert_eq!(ids, ["djvc", "ailleurs", "e-sky"]);
}

#[tokio::test]
async fn a_refused_key_of_one_connector_leaves_the_others_and_is_told_with_its_connector() {
    let proof = Proof::new(proof_world());
    let survey = connector::survey(both(&proof), keys(&["refusee", "quota"]), (0, NOW)).await;
    assert_eq!(survey.accounts.len(), 2, "ceux de Buffer");
    let told: Vec<(String, usize, String)> = survey
        .failures
        .iter()
        .map(|failure| (failure.connector.clone(), failure.key, failure.to_string()))
        .collect();
    assert_eq!(
        told,
        [
            (
                PROOF.to_owned(),
                0,
                "clé 1 : clé refusée par Épreuve".to_owned()
            ),
            (
                PROOF.to_owned(),
                1,
                "clé 2 : Épreuve limite les requêtes, réessayer plus tard".to_owned()
            ),
        ]
    );
}

#[tokio::test]
async fn what_the_card_does_not_declare_is_never_asked() {
    let mut proof = Proof::new(proof_world());
    proof.lacks = vec![
        (Capability::PostFigures, "pas de chiffres".into()),
        (Capability::AccountFigures, "pas d'abonnés".into()),
        (Capability::Status, "pas de file".into()),
    ];
    let mut connectors = Connectors::default();
    connectors.plug(Arc::new(proof.clone()));
    let mut keys = Keychain::default();
    let _added = keys.of_mut(PROOF).add("p1");
    let survey = connector::survey(connectors.clone(), keys.clone(), (0, NOW)).await;
    let desk = connector::desk(connectors, keys).await;
    assert_eq!(survey.accounts.len(), 2);
    assert!(survey.posts.is_empty() && desk.posts.is_empty());
    assert_eq!(proof.seen().calls, ["roster", "roster"]);
}

#[tokio::test]
async fn the_desk_of_two_connectors_files_each_post_under_its_connector_and_the_kept_account() {
    let mut world = proof_world();
    world.queue = vec![Queued {
        id: "q1".into(),
        channel: "e-djvc".into(),
        status: "scheduled".into(),
        text: "Bientôt".into(),
        link: String::new(),
        reason: String::new(),
        at: Some(NOW + DAY),
        key: 0,
        connector: String::new(),
    }];
    let proof = Proof::new(world);
    let desk = connector::desk(both(&proof), keys(&["p1"])).await;
    let packs: Vec<(&str, &str)> = desk
        .packs
        .iter()
        .map(|pack| (pack.connector.as_str(), pack.name.as_str()))
        .collect();
    assert_eq!(
        packs,
        [("buffer", "moi@exemple.fr"), (PROOF, "p1@epreuve.test")]
    );
    assert_eq!(desk.accounts.len(), 3);
    let queued = desk.posts.iter().find(|post| post.id == "q1");
    assert_eq!(
        queued.map(|post| (post.connector.as_str(), post.key, post.channel.as_str())),
        Some((PROOF, 0, "e-djvc"))
    );
    let buffer = desk.posts.iter().filter(|post| post.connector == "buffer");
    let channels: Vec<&str> = buffer.map(|post| post.channel.as_str()).collect();
    assert_eq!(
        channels,
        ["e-djvc", "ailleurs"],
        "le djvc de Buffer devient celui gardé"
    );
}
