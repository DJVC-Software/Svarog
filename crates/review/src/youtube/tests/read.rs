//! La chaîne, ses vidéos et leurs chiffres, lus sur le faux Google ; le
//! jeton d'accès rafraîchi une fois, un consentement retiré, un quota.

use super::{ACCESS, CHANNEL, served};
use crate::connector::{Connector, Fault};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Trois vidéos : publiée, programmée, refusée.
const VIDEOS: &str = r#"{"items": [
  {"id": "v-pub", "snippet": {"title": "Le film", "publishedAt": "2026-12-20T10:00:00Z"},
   "status": {"uploadStatus": "processed", "privacyStatus": "public"},
   "statistics": {"viewCount": "1500", "likeCount": "90", "commentCount": "7"}},
  {"id": "v-prog", "snippet": {"title": "Demain", "publishedAt": "2026-12-24T10:00:00Z"},
   "status": {"uploadStatus": "processed", "privacyStatus": "private", "publishAt": "2027-01-02T09:00:00Z"}},
  {"id": "v-ko", "snippet": {"title": "Doublon", "publishedAt": "2026-12-23T10:00:00Z"},
   "status": {"uploadStatus": "rejected", "privacyStatus": "private", "rejectionReason": "duplicate"}}
]}"#;

/// La liste des envois.
const ITEMS: &str = r#"{"items": [
  {"contentDetails": {"videoId": "v-pub"}}, {"contentDetails": {"videoId": "v-prog"}},
  {"contentDetails": {"videoId": "v-ko"}}
]}"#;

#[tokio::test]
async fn the_consent_gives_its_channel_and_the_access_token_is_reused() -> TestResult {
    let (fake, youtube, key) = served().await?;
    fake.route("GET", "/youtube/v3/channels", vec![json(200, CHANNEL)]);
    let roster = youtube.roster(&key).await?;
    let _again = youtube.roster(&key).await?;
    let account = roster.accounts.first().ok_or("aucune chaîne")?;
    assert_eq!(
        (
            account.id.as_str(),
            account.handle.as_str(),
            account.network.as_str()
        ),
        ("youtube:UC_x5XG1OV2P6uZZ5FSM9Ttw", "@djvc", "youtube")
    );
    let heard = fake.heard();
    let tokens: Vec<_> = heard
        .iter()
        .filter(|heard| heard.path == "/token")
        .collect();
    assert_eq!(tokens.len(), 1);
    let form = String::from_utf8_lossy(&tokens[0].body).into_owned();
    assert!(
        form.contains("grant_type=refresh_token") && form.contains("client_secret=GOCSPX-epreuve")
    );
    let channel = heard
        .iter()
        .find(|heard| heard.path.starts_with("/youtube/v3/channels"));
    let said = channel.and_then(|heard| heard.header("authorization"));
    assert_eq!(said, Some(format!("Bearer {ACCESS}").as_str()));
    Ok(())
}

#[tokio::test]
async fn a_withdrawn_consent_is_a_refused_key() -> TestResult {
    let (fake, youtube, key) = served().await?;
    let withdrawn =
        r#"{"error": "invalid_grant", "error_description": "Token has been expired or revoked."}"#;
    fake.route("POST", "/token", vec![json(400, withdrawn)]);
    let fault = youtube.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(fault, Some(Fault::KeyRefused));
    Ok(())
}

#[tokio::test]
async fn a_spent_quota_says_so() -> TestResult {
    let (fake, youtube, key) = served().await?;
    let quota = r#"{"error": {"code": 403, "message": "The request cannot be completed because you have exceeded your quota.",
      "errors": [{"message": "…", "domain": "youtube.quota", "reason": "quotaExceeded"}]}}"#;
    fake.route("GET", "/youtube/v3/channels", vec![json(403, quota)]);
    let fault = youtube.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(fault, Some(Fault::Throttled));
    Ok(())
}

#[tokio::test]
async fn the_public_videos_carry_their_views_likes_and_comments() -> TestResult {
    let (fake, youtube, key) = served().await?;
    fake.route("GET", "/youtube/v3/channels", vec![json(200, CHANNEL)]);
    fake.route("GET", "/youtube/v3/playlistItems", vec![json(200, ITEMS)]);
    fake.route("GET", "/youtube/v3/videos", vec![json(200, VIDEOS)]);
    let roster = youtube.roster(&key).await?;
    let posts = youtube.harvest(&key, &roster, 1_796_000_000).await?;
    let [post] = posts.as_slice() else {
        return Err(format!("une vidéo attendue, {} rendues", posts.len()).into());
    };
    let figures = &post.harvest;
    assert_eq!(
        (figures.views, figures.reactions, figures.comments),
        (1500.0, 90.0, 7.0)
    );
    assert_eq!(post.sheet.link, "https://www.youtube.com/watch?v=v-pub");
    Ok(())
}

#[tokio::test]
async fn the_queue_says_scheduled_sent_and_rejected_with_its_reason() -> TestResult {
    let (fake, youtube, key) = served().await?;
    fake.route("GET", "/youtube/v3/channels", vec![json(200, CHANNEL)]);
    fake.route("GET", "/youtube/v3/playlistItems", vec![json(200, ITEMS)]);
    fake.route("GET", "/youtube/v3/videos", vec![json(200, VIDEOS)]);
    let roster = youtube.roster(&key).await?;
    let queue = youtube.queue(&key, &roster).await?;
    let said: Vec<(&str, &str, &str)> = queue
        .iter()
        .map(|post| (post.id.as_str(), post.status.as_str(), post.reason.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("v-pub", "sent", ""),
            ("v-prog", "scheduled", ""),
            ("v-ko", "error", "duplicate")
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_subscribers_come_from_the_channel() -> TestResult {
    let (fake, youtube, key) = served().await?;
    fake.route("GET", "/youtube/v3/channels", vec![json(200, CHANNEL)]);
    let roster = youtube.roster(&key).await?;
    let account = roster.accounts.first().ok_or("aucune chaîne")?;
    let audience = youtube.audience(&key, account).await?;
    assert!((audience.followers - 1234.0).abs() < f64::EPSILON);
    Ok(())
}
