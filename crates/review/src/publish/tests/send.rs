//! L'envoi : dépôts sur le faux site, posts sur le faux Buffer.

use std::path::PathBuf;
use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::{FakeSite, Noted, buffer, site};
use crate::buffer::tests::{Fake, chain, connectors};
use crate::buffer::{Account, Graphql};
use crate::connector::{self, Keychain};
use crate::publish::request::{Kind, Request};
use crate::publish::send::{Sending, send};

fn account(id: &str, network: &str, key: usize) -> Account {
    Account {
        id: id.into(),
        name: id.into(),
        network: network.into(),
        key,
        ..Account::default()
    }
}

fn keys() -> Keychain {
    chain(&["k1", "k2"])
}

fn sending(accounts: Vec<Account>, files: &[&str], kind: Kind) -> Sending {
    Sending {
        request: Request {
            channels: accounts.iter().map(|account| account.id.clone()).collect(),
            files: files.iter().map(PathBuf::from).collect(),
            kind,
            caption: "Bonjour".into(),
            when: Some(1_900_000_000),
            ai: true,
        },
        accounts,
        keys: keys(),
        site: site(),
    }
}

#[tokio::test]
async fn each_account_gets_its_post_with_the_key_of_its_organization_and_the_right_link() {
    let noted = Noted::default();
    let graphql: Arc<dyn Graphql> = Arc::new(Fake::new(buffer(&[], &noted)));
    let accounts = vec![
        account("ig", "instagram", 0),
        account("x", "twitter", 1),
        account("refuse", "tiktok", 0),
    ];
    let sent = send(
        connectors(graphql),
        Arc::new(FakeSite),
        sending(accounts, &["photo.png"], Kind::Post),
    )
    .await;
    assert_eq!(sent.created, 2);
    assert_eq!(
        sent.refusals,
        ["refuse : Buffer refuse la requête : photo refusée"]
    );
    let created = noted.created();
    assert_eq!(created[0].0, "k1");
    assert_eq!(created[1].0, "k2");
    // Une image Instagram en post : recadrée pour le fil ; sur X, telle quelle.
    assert_eq!(
        created[0].1["assets"][0]["image"]["url"],
        "https://site.test/photo.png?f=fil"
    );
    assert_eq!(
        created[1].1["assets"][0]["image"]["url"],
        "https://site.test/photo.png?f=brut"
    );
    let instagram = &created[0].1["metadata"]["instagram"];
    assert_eq!(
        (
            instagram["type"].as_str(),
            instagram["shouldShareToFeed"].as_bool()
        ),
        (Some("post"), Some(true))
    );
    assert_eq!(created[0].1["mode"], "customScheduled");
    assert_eq!(created[0].1["dueAt"], "2030-03-17T17:46:40Z");
}

#[tokio::test]
async fn an_instagram_story_image_goes_as_jpeg_and_out_of_the_feed() {
    let noted = Noted::default();
    let graphql: Arc<dyn Graphql> = Arc::new(Fake::new(buffer(&[], &noted)));
    let mut sending = sending(
        vec![account("ig", "instagram", 0)],
        &["photo.png"],
        Kind::Story,
    );
    sending.request.when = None;
    let sent = send(connectors(graphql), Arc::new(FakeSite), sending).await;
    assert_eq!(sent.created, 1);
    let created = noted.created();
    assert_eq!(
        created[0].1["assets"][0]["image"]["url"],
        "https://site.test/photo.png?f=jpeg"
    );
    assert_eq!(
        created[0].1["metadata"]["instagram"]["shouldShareToFeed"],
        false
    );
    assert_eq!(created[0].1["mode"], "shareNow");
}

#[tokio::test]
async fn a_file_the_site_refuses_stops_the_publication_before_buffer() {
    let noted = Noted::default();
    let graphql: Arc<dyn Graphql> = Arc::new(Fake::new(buffer(&[], &noted)));
    let sending = sending(
        vec![account("tt", "tiktok", 0)],
        &["refuse.mp4"],
        Kind::Reel,
    );
    let sent = send(connectors(graphql), Arc::new(FakeSite), sending).await;
    assert_eq!(sent.created, 0);
    assert_eq!(
        sent.refusals,
        ["refuse.mp4 : fichier trop gros pour le site"]
    );
    assert!(noted.created().is_empty());
}

#[tokio::test]
async fn the_desk_lists_the_accounts_and_posts_of_every_key_and_a_post_is_deleted()
-> Result<(), Box<dyn std::error::Error>> {
    let noted = Noted::default();
    let graphql: Arc<dyn Graphql> = Arc::new(Fake::new(buffer(
        &[("ig", "instagram"), ("x", "twitter")],
        &noted,
    )));
    let plugged = connectors(graphql);
    let desk = connector::desk(plugged.clone(), keys()).await;
    let names: Vec<&str> = desk.packs.iter().map(|pack| pack.name.as_str()).collect();
    assert_eq!(names, ["k1@buffer.test", "k2@buffer.test"]);
    assert_eq!(desk.accounts.len(), 4);
    assert_eq!(desk.accounts[2].id, "ig-k2");
    assert_eq!(desk.accounts[2].key, 1);
    assert_eq!(desk.posts.len(), 2);
    assert_eq!(
        (desk.posts[0].label(), desk.posts[0].deletable()),
        ("programmé", true)
    );
    let buffer = plugged.get(connector::BUFFER).ok_or("Buffer débranché")?;
    let deleted = buffer
        .connector
        .delete(&SecretString::new("k2"), "p-k2")
        .await;
    assert!(deleted.is_ok());
    assert_eq!(noted.deleted(), ["p-k2"]);
    Ok(())
}
