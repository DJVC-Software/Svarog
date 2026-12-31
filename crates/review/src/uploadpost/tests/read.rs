//! Les comptes, la file et les chiffres d'Upload-Post, lus sur le faux
//! serveur.

use super::{KEY, USERS, account, served};
use crate::buffer::Media;
use crate::connector::{Connector, Fault, Roster};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `GET /api/uploadposts/schedule`, d'après l'exemple de la documentation.
const SCHEDULE: &str = r#"{"scheduled_posts": [
  {"job_id": "a1b2c3d4e5f67890a1b2c3d4e5f67890", "scheduled_date": "2027-01-02T09:00:00Z",
   "post_type": "video", "profile_username": "your_platform_user_id_1",
   "title": "Merry Christmas!", "external_id": null, "platforms": ["instagram", "facebook"],
   "has_preview": true, "preview_url": null}
], "total": 1, "limit": null, "offset": 0}"#;

/// `GET /api/uploadposts/history`, d'après l'exemple de la documentation,
/// et un envoi en échec.
const HISTORY: &str = r#"{"history": [
  {"user_email": "user@example.com", "profile_username": "your_platform_user_id_1",
   "platform": "instagram", "media_type": "video", "upload_timestamp": "2026-12-20T10:22:33.123Z",
   "success": true, "platform_post_id": "1789654321", "post_url": "https://instagram.com/p/abc123",
   "media_size_bytes": 12345678, "post_title": "Title", "post_caption": "Description",
   "is_async": false, "job_id": null, "dashboard": true, "request_id": "req_123",
   "request_total_platforms": 1},
  {"profile_username": "your_platform_user_id_1", "platform": "facebook", "media_type": "photo",
   "upload_timestamp": "2026-12-19T10:00:00Z", "success": false, "post_url": null,
   "error_message": "Expired access token", "request_id": "req_122"}
], "in_progress": [], "total": 2, "page": 1, "limit": 50}"#;

/// `GET /api/uploadposts/post-analytics/req_123`, d'après l'exemple.
const ANALYTICS: &str = r#"{"success": true,
  "post": {"request_id": "req_123", "media_type": "video"},
  "platforms": {"instagram": {"success": true, "platform_post_id": "1789654321",
    "post_url": "https://instagram.com/p/abc123",
    "post_metrics": {"views": 5200, "likes": 120, "comments": 8, "favorites": 3},
    "post_metrics_source": "platform_api"}}}"#;

/// Les comptes Facebook et Instagram du premier profil.
fn both() -> Roster {
    Roster {
        accounts: vec![
            account("instagram", "instagram"),
            account("facebook", "facebook"),
        ],
        ..Roster::default()
    }
}

/// Le compte d'un identifiant, sans le préfixe du premier profil.
fn short(id: &str) -> &str {
    id.strip_prefix("uploadpost:your_platform_user_id_1:")
        .unwrap_or(id)
}

#[tokio::test]
async fn each_profile_gives_its_linked_accounts() -> TestResult {
    let (fake, upload, key) = served().await?;
    fake.route("GET", "/api/uploadposts/users", vec![json(200, USERS)]);
    let roster = upload.roster(&key).await?;
    let seen: Vec<String> = roster
        .accounts
        .iter()
        .map(|account| {
            format!(
                "{} {} {}",
                short(&account.id),
                account.network,
                account.name
            )
        })
        .collect();
    let linked = [
        "facebook facebook FB User",
        "instagram instagram IG User",
        "x twitter Le X",
    ];
    assert_eq!(seen, linked, "le TikTok à moitié relié n'est pas un compte");
    assert_eq!(roster.accounts[1].handle, "ig_user");
    assert!(
        roster.accounts[2].disconnected,
        "X demande d'être relié de nouveau"
    );
    let heard = fake.heard();
    let said = heard
        .first()
        .and_then(|heard| heard.header("authorization"));
    assert_eq!(said, Some(format!("Apikey {KEY}").as_str()));
    Ok(())
}

#[tokio::test]
async fn an_expired_key_is_refused() -> TestResult {
    let (fake, upload, key) = served().await?;
    let invalid = r#"{ "success": false, "message": "Invalid or expired token" }"#;
    fake.route("GET", "/api/uploadposts/users", vec![json(401, invalid)]);
    let refused = upload.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(refused, Some(Fault::KeyRefused));
    Ok(())
}

#[tokio::test]
async fn the_queue_holds_the_scheduled_jobs_then_the_last_sent() -> TestResult {
    let (fake, upload, key) = served().await?;
    fake.route(
        "GET",
        "/api/uploadposts/schedule",
        vec![json(200, SCHEDULE)],
    );
    fake.route("GET", "/api/uploadposts/history", vec![json(200, HISTORY)]);
    let queue = upload.queue(&key, &both()).await?;
    let lines: Vec<String> = queue
        .iter()
        .map(|queued| format!("{} {} {}", queued.id, short(&queued.channel), queued.status))
        .collect();
    let job = "a1b2c3d4e5f67890a1b2c3d4e5f67890";
    let expected = [
        format!("{job} instagram scheduled"),
        format!("{job} facebook scheduled"),
        "req_123 instagram sent".to_owned(),
        "req_122 facebook error".to_owned(),
    ];
    assert_eq!(lines, expected);
    assert_eq!(queue[0].at, Some(1_798_880_400));
    assert_eq!(queue[3].reason, "Expired access token");
    Ok(())
}

#[tokio::test]
async fn the_figures_of_each_sent_post_are_read_by_its_request() -> TestResult {
    let (fake, upload, key) = served().await?;
    fake.route("GET", "/api/uploadposts/history", vec![json(200, HISTORY)]);
    fake.route(
        "GET",
        "/api/uploadposts/post-analytics/req_123",
        vec![json(200, ANALYTICS)],
    );
    let posts = upload
        .harvest(&key, &both(), 1_798_000_000 - 30 * 86_400)
        .await?;
    assert_eq!(posts.len(), 1, "l'envoi en échec n'a pas de chiffres");
    let post = &posts[0];
    assert_eq!(post.account, "uploadpost:your_platform_user_id_1:instagram");
    assert_eq!(
        (post.harvest.views, post.harvest.reactions),
        (5200.0, 120.0)
    );
    assert_eq!(
        (post.sheet.link.as_str(), post.sheet.media),
        ("https://instagram.com/p/abc123", Media::Video)
    );
    let heard = fake.heard();
    let asked = heard
        .last()
        .map(|heard| heard.path.clone())
        .unwrap_or_default();
    assert_eq!(
        asked,
        "/api/uploadposts/post-analytics/req_123?platform=instagram"
    );
    Ok(())
}

#[tokio::test]
async fn the_followers_come_from_the_profile_analytics() -> TestResult {
    let (fake, upload, key) = served().await?;
    let analytics = r#"{"instagram": {"followers": 47, "reach": 1250, "views": 3400}}"#;
    fake.route(
        "GET",
        "/api/analytics/your_platform_user_id_1",
        vec![json(200, analytics)],
    );
    let audience = upload
        .audience(&key, &account("instagram", "instagram"))
        .await?;
    assert!((audience.followers - 47.0).abs() < f64::EPSILON);
    Ok(())
}
