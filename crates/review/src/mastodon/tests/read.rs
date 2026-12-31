//! Les comptes, les chiffres et la file, lus sur le faux serveur.

use super::{ME, TOKEN, served};
use crate::buffer::Media;
use crate::connector::{Connector, Fault};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Deux posts, le second ancien, d'après l'exemple de `Status`.
const STATUSES: &str = r#"[
  {"id": "103270115826048975", "created_at": "2026-12-20T10:00:00.000Z",
   "content": "<p>Le montage &amp; la couleur<br>#svarog</p>",
   "url": "https://mastodon.social/@trwnh/103270115826048975",
   "favourites_count": 12, "reblogs_count": 3, "replies_count": 2,
   "media_attachments": [{"id": "22345792", "type": "video"}]},
  {"id": "103270115826048000", "created_at": "2026-01-01T10:00:00.000Z",
   "content": "<p>Ancien</p>", "url": null,
   "favourites_count": 1, "reblogs_count": 0, "replies_count": 0,
   "media_attachments": []}
]"#;

#[tokio::test]
async fn the_token_gives_its_account_on_its_instance() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(200, ME)],
    );
    let roster = mastodon.roster(&key).await?;
    let account = roster.accounts.first().ok_or("aucun compte")?;
    let host = fake.address.trim_start_matches("http://");
    assert_eq!(account.id, format!("mastodon:{host}:14715"));
    assert_eq!(account.handle, format!("@trwnh@{host}"));
    assert_eq!(account.name, "infinite love ⴳ");
    assert_eq!(roster.owner.as_deref(), Some(account.handle.as_str()));
    let heard = fake.heard();
    let said = heard
        .first()
        .and_then(|heard| heard.header("authorization"));
    assert_eq!(said, Some(format!("Bearer {TOKEN}").as_str()));
    Ok(())
}

#[tokio::test]
async fn a_refused_token_says_so() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    let invalid = r#"{"error": "The access token is invalid"}"#;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(401, invalid)],
    );
    let refused = mastodon.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(refused, Some(Fault::KeyRefused));
    Ok(())
}

#[tokio::test]
async fn a_spent_quota_says_so() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    let throttled = r#"{"error": "Too many requests"}"#;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(429, throttled)],
    );
    let refused = mastodon.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(refused, Some(Fault::Throttled));
    Ok(())
}

#[tokio::test]
async fn the_posts_since_a_date_carry_their_favourites_reblogs_and_replies() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(200, ME)],
    );
    fake.route(
        "GET",
        "/api/v1/accounts/14715/statuses",
        vec![json(200, STATUSES)],
    );
    let roster = mastodon.roster(&key).await?;
    let december = 1_796_000_000;
    let posts = mastodon.harvest(&key, &roster, december).await?;
    let [post] = posts.as_slice() else {
        return Err(format!("un post attendu, {} rendus", posts.len()).into());
    };
    assert_eq!(
        (
            post.harvest.reactions,
            post.harvest.shares,
            post.harvest.comments
        ),
        (12.0, 3.0, 2.0)
    );
    assert_eq!(post.sheet.text, "Le montage & la couleur\n#svarog");
    assert_eq!(post.sheet.media, Media::Video);
    Ok(())
}

#[tokio::test]
async fn the_queue_puts_the_scheduled_posts_before_the_sent_ones() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(200, ME)],
    );
    let scheduled = r#"[{"id": "3221", "scheduled_at": "2027-01-02T09:00:00.000Z",
        "params": {"text": "Demain"}, "media_attachments": []}]"#;
    fake.route(
        "GET",
        "/api/v1/scheduled_statuses",
        vec![json(200, scheduled)],
    );
    fake.route(
        "GET",
        "/api/v1/accounts/14715/statuses",
        vec![json(200, STATUSES)],
    );
    let roster = mastodon.roster(&key).await?;
    let queue = mastodon.queue(&key, &roster).await?;
    let said: Vec<(&str, &str)> = queue
        .iter()
        .map(|post| (post.id.as_str(), post.status.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("3221", "scheduled"),
            ("103270115826048975", "sent"),
            ("103270115826048000", "sent")
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_followers_come_from_the_account_of_the_token() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "GET",
        "/api/v1/accounts/verify_credentials",
        vec![json(200, ME)],
    );
    let roster = mastodon.roster(&key).await?;
    let account = roster.accounts.first().ok_or("aucun compte")?;
    let audience = mastodon.audience(&key, account).await?;
    assert!((audience.followers - 821.0).abs() < f64::EPSILON);
    Ok(())
}
