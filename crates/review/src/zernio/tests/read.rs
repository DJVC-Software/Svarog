//! Les comptes, la file et les chiffres de Zernio, lus sur le faux serveur.

use super::{ACCOUNTS, KEY, error, served};
use crate::buffer::{Account, Media};
use crate::connector::{Connector, Fault, Roster};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `GET /posts` : publié sur X, en échec sur `LinkedIn`, d'après
/// l'exemple de la spécification ; puis un post programmé, et un brouillon.
const POSTS: &str = r#"{"data": [
  {"id": "65f1c0a9e2b5af0012ab34cd", "status": "partial", "content": "We just launched!",
   "scheduledFor": "2026-12-10T14:00:00.000Z", "platforms": [
     {"id": "l1", "platform": "twitter", "accountId": "64e1f0a9e2b5af0012ab34cd",
      "status": "published", "publishedAt": "2026-12-10T14:00:03.000Z",
      "platformPostId": "1866412345678901234",
      "platformPostUrl": "https://x.com/acme/status/1866412345678901234", "error": null},
     {"id": "l2", "platform": "linkedin", "accountId": "64e1f0a9e2b5af0012ab34cf",
      "status": "failed", "publishedAt": null, "platformPostUrl": null,
      "error": {"message": "Token expired", "category": "auth", "source": "platform"}}]},
  {"id": "65f1c0a9e2b5af0012ab3500", "status": "scheduled", "content": "Bientôt",
   "scheduledFor": "2027-01-02T09:00:00.000Z", "platforms": [
     {"id": "l3", "platform": "twitter", "accountId": "64e1f0a9e2b5af0012ab34cd",
      "status": "pending", "publishedAt": null, "platformPostUrl": null, "error": null}]},
  {"id": "65f1c0a9e2b5af0012ab3501", "status": "draft", "content": "Brouillon",
   "scheduledFor": "2027-01-03T09:00:00.000Z", "platforms": [
     {"id": "l4", "platform": "twitter", "accountId": "64e1f0a9e2b5af0012ab34cd",
      "status": "pending"}]}
], "pagination": {"nextCursor": null, "hasMore": false}}"#;

/// `GET /metrics/posts?include=post`, d'après l'exemple de la
/// spécification, et une publication d'avant la fenêtre.
const METRICS: &str = r#"{"data": [
  {"postId": "65f1c0a9e2b5af0012ab34cd", "externalPostId": "6650a1b2c3d4e5f6a7b8c9e0",
   "accountId": "64e1f0a9e2b5af0012ab34cd", "profileId": "64f0a1b2c3d4e5f6a7b8c9d0",
   "platform": "twitter", "platformPostId": "1866412345678901234",
   "platformPostUrl": "https://x.com/acme/status/1866412345678901234",
   "publishedAt": "2026-11-16T08:46:55.000Z", "lastSyncedAt": "2026-12-04T09:54:13.000Z",
   "syncStatus": "synced", "syncError": null, "isOwner": true, "isAd": false,
   "metrics": {"impressions": 1110, "reach": 750, "likes": 46, "comments": 7, "shares": 3,
               "saves": null, "engagement": 56, "engagementRate": 5.05},
   "post": {"content": "We just launched!", "thumbnailUrl": null, "mediaType": "video",
            "mediaItems": [], "videoDurationSeconds": 31}},
  {"postId": null, "externalPostId": "6650a1b2c3d4e5f6a7b8c9e1",
   "accountId": "64e1f0a9e2b5af0012ab34cd", "platformPostUrl": null,
   "publishedAt": "2026-01-02T08:00:00.000Z", "metrics": {"likes": 1}, "post": null}
], "pagination": {"nextCursor": null, "hasMore": false},
   "meta": {"entity": "posts", "granularity": "total"}}"#;

/// Le compte X de l'exemple, tel que le roster le rend.
fn acme() -> Roster {
    Roster {
        accounts: vec![Account {
            id: "zernio:64e1f0a9e2b5af0012ab34cd".into(),
            network: "twitter".into(),
            ..Account::default()
        }],
        ..Roster::default()
    }
}

#[tokio::test]
async fn the_key_gives_the_accounts_where_one_can_post() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("GET", "/accounts", vec![json(200, ACCOUNTS)]);
    let roster = zernio.roster(&key).await?;
    let names: Vec<&str> = roster
        .accounts
        .iter()
        .map(|account| account.name.as_str())
        .collect();
    assert_eq!(names, ["Acme"]);
    let account = &roster.accounts[0];
    assert_eq!(account.id, "zernio:64e1f0a9e2b5af0012ab34cd");
    assert_eq!(
        (account.network.as_str(), account.handle.as_str()),
        ("twitter", "acme")
    );
    assert!(account.avatar.ends_with("acme.jpg"));
    let heard = fake.heard();
    let said = heard
        .first()
        .and_then(|heard| heard.header("authorization"));
    assert_eq!(said, Some(format!("Bearer {KEY}").as_str()));
    Ok(())
}

#[tokio::test]
async fn a_refused_key_and_a_quota_are_told_apart() -> TestResult {
    let (fake, zernio, key) = served().await?;
    let invalid = error("invalid_credentials", "Invalid API key");
    fake.route("GET", "/accounts", vec![json(401, &invalid)]);
    let refused = zernio.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(refused, Some(Fault::KeyRefused));
    let limited = error("rate_limited", "Too many requests");
    fake.route("GET", "/accounts", vec![json(429, &limited)]);
    let throttled = zernio
        .roster(&key)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        throttled.as_deref(),
        Some("Zernio limite les requêtes, réessayer plus tard")
    );
    Ok(())
}

#[tokio::test]
async fn the_queue_has_one_line_per_destination_and_no_draft() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("GET", "/posts", vec![json(200, POSTS)]);
    let queue = zernio.queue(&key, &acme()).await?;
    let lines: Vec<(&str, &str)> = queue
        .iter()
        .map(|queued| (queued.id.as_str(), queued.status.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("65f1c0a9e2b5af0012ab34cd", "sent"),
            ("65f1c0a9e2b5af0012ab3500", "scheduled")
        ]
    );
    assert_eq!(
        queue[0].link,
        "https://x.com/acme/status/1866412345678901234"
    );
    assert_eq!(queue[1].at, Some(1_798_880_400));
    Ok(())
}

#[tokio::test]
async fn a_failed_destination_says_why() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("GET", "/posts", vec![json(200, POSTS)]);
    let mut roster = acme();
    roster.accounts.push(Account {
        id: "zernio:64e1f0a9e2b5af0012ab34cf".into(),
        ..Account::default()
    });
    let queue = zernio.queue(&key, &roster).await?;
    let failed = queue
        .iter()
        .find(|queued| queued.status == "error")
        .ok_or("aucun échec")?;
    assert_eq!(failed.reason, "Token expired");
    Ok(())
}

#[tokio::test]
async fn the_figures_of_a_publication_are_read_since_the_window() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("GET", "/metrics/posts", vec![json(200, METRICS)]);
    let since = 1_798_000_000 - 120 * 86_400;
    let posts = zernio.harvest(&key, &acme(), since).await?;
    assert_eq!(posts.len(), 1, "la publication de janvier est hors fenêtre");
    let post = &posts[0];
    assert_eq!(post.account, "zernio:64e1f0a9e2b5af0012ab34cd");
    assert_eq!(
        (
            post.harvest.views,
            post.harvest.reactions,
            post.harvest.comments
        ),
        (1110.0, 46.0, 7.0)
    );
    assert_eq!(
        (post.sheet.text.as_str(), post.sheet.media),
        ("We just launched!", Media::Video)
    );
    let heard = fake.heard();
    let path = heard
        .first()
        .map(|heard| heard.path.clone())
        .unwrap_or_default();
    assert!(
        path.contains("accountId=64e1f0a9e2b5af0012ab34cd"),
        "{path}"
    );
    assert!(path.contains("include=post"), "{path}");
    Ok(())
}

#[tokio::test]
async fn the_followers_are_those_zernio_last_read() -> TestResult {
    let (fake, zernio, key) = served().await?;
    let one = r#"{"id": "64e1f0a9e2b5af0012ab34cd", "platform": "twitter", "username": "acme",
        "status": "connected", "isEnabled": true, "followersCount": 4210}"#;
    fake.route(
        "GET",
        "/accounts/64e1f0a9e2b5af0012ab34cd",
        vec![json(200, one)],
    );
    let audience = zernio.audience(&key, &acme().accounts[0]).await?;
    assert!((audience.followers - 4210.0).abs() < f64::EPSILON);
    Ok(())
}
