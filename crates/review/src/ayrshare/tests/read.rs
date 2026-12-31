//! Les comptes, la file et les chiffres d'Ayrshare, lus sur le faux
//! serveur.

use super::{KEY, USER, account, served};
use crate::connector::{Connector, Fault, Roster};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `GET /history`, d'après l'exemple de la documentation : un post parti
/// sur Facebook et X, un programmé, un supprimé.
const HISTORY: &str = r#"{"history": [
  {"status": "success", "platforms": ["twitter", "facebook"], "created": "2026-12-20T17:25:06Z",
   "post": "Sometimes we need to take a break for lunch.",
   "scheduleDate": {"_seconds": 1766251506, "_nanoseconds": 0, "utc": "2026-12-20T17:25:06Z"},
   "type": "now", "postIds": [
     {"platform": "twitter", "id": "1288890036000983105", "status": "success"},
     {"id": "104923907983682_108329970009742", "status": "success", "platform": "facebook",
      "isVideo": true, "postUrl": "https://www.facebook.com/104923907983682_108329970009742"}],
   "id": "vxEpIZ3yQ3nyRWz2J3Jr"},
  {"status": "pending", "platforms": ["facebook"], "created": "2026-12-21T10:00:00Z",
   "post": "Bientôt", "scheduleDate": "2027-01-02T09:00:00Z", "type": "scheduled",
   "postIds": [], "id": "IUiaqFkQP96UJJXYjRpv"},
  {"errors": [], "post": "This is the  post I sent", "platforms": ["facebook"], "postIds": [],
   "type": "now", "created": "2022-05-20T17:25:06Z", "status": "deleted",
   "id": "rhn6u7wwz2WxGv6MZGK9"}
]}"#;

/// Facebook, seul relié.
fn facebook() -> Roster {
    Roster {
        accounts: vec![account("facebook", Some("x7QmA2bC9dEfG4hJkL1n"))],
        ..Roster::default()
    }
}

#[tokio::test]
async fn each_linked_account_is_an_account_with_its_name_and_avatar() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    fake.route("GET", "/user", vec![json(200, USER)]);
    let roster = ayrshare.roster(&key).await?;
    let ids: Vec<&str> = roster
        .accounts
        .iter()
        .map(|account| account.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "ayrshare:facebook:x7QmA2bC9dEfG4hJkL1n",
            "ayrshare:instagram:p3RtU8vWx1YzA5bC7dEf",
            "ayrshare:instagram:k9LmN2oPq4RsT6uV8wXy",
        ]
    );
    let instagram = &roster.accounts[1];
    assert_eq!(instagram.handle, "ayrshare");
    assert!(instagram.avatar.ends_with("instagram.jpeg"));
    assert_eq!(roster.accounts[2].name, "ayrshare_labs");
    assert_eq!(roster.owner.as_deref(), Some("createur@example.com"));
    let heard = fake.heard();
    let said = heard
        .first()
        .and_then(|heard| heard.header("authorization"));
    assert_eq!(said, Some(format!("Bearer {KEY}").as_str()));
    Ok(())
}

#[tokio::test]
async fn a_refused_key_and_the_request_limit_are_told_apart() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    fake.route(
        "GET",
        "/user",
        vec![json(401, r#"{"status": "error", "code": 102}"#)],
    );
    let refused = ayrshare.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(refused, Some(Fault::KeyRefused));
    fake.route(
        "GET",
        "/user",
        vec![json(429, r#"{"status": "error", "code": 105}"#)],
    );
    let throttled = ayrshare.roster(&key).await.err().map(|error| error.fault);
    assert_eq!(throttled, Some(Fault::Throttled));
    Ok(())
}

#[tokio::test]
async fn the_queue_is_the_history_without_the_deleted_posts() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    fake.route("GET", "/history", vec![json(200, HISTORY)]);
    let queue = ayrshare.queue(&key, &facebook()).await?;
    let lines: Vec<(&str, &str)> = queue
        .iter()
        .map(|queued| (queued.id.as_str(), queued.status.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("vxEpIZ3yQ3nyRWz2J3Jr", "sent"),
            ("IUiaqFkQP96UJJXYjRpv", "scheduled")
        ]
    );
    assert_eq!(
        queue[0].link,
        "https://www.facebook.com/104923907983682_108329970009742"
    );
    assert_eq!(queue[1].at, Some(1_798_880_400));
    Ok(())
}

#[tokio::test]
async fn an_empty_history_is_an_empty_queue() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let none = r#"{"action": "history", "status": "error", "code": 221,
        "message": "History not found for the past 30 days."}"#;
    fake.route("GET", "/history", vec![json(400, none)]);
    assert!(ayrshare.queue(&key, &facebook()).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn the_figures_of_a_sent_post_are_read_by_its_id() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    fake.route("GET", "/history", vec![json(200, HISTORY)]);
    let figures = r#"{"status": "success", "code": 200, "id": "vxEpIZ3yQ3nyRWz2J3Jr",
      "facebook": {"id": "104923907983682_108329970009742",
        "postUrl": "https://www.facebook.com/104923907983682_108329970009742",
        "analytics": {"videoViews": 900, "likeCount": 40, "commentsCount": 5, "sharesCount": 2}}}"#;
    fake.route("POST", "/analytics/post", vec![json(200, figures)]);
    let posts = ayrshare.harvest(&key, &facebook(), 1_766_000_000).await?;
    assert_eq!(posts.len(), 1);
    let post = &posts[0];
    assert_eq!(post.account, "ayrshare:facebook:x7QmA2bC9dEfG4hJkL1n");
    assert_eq!(
        (
            post.harvest.views,
            post.harvest.reactions,
            post.harvest.comments,
            post.harvest.shares
        ),
        (900.0, 40.0, 5.0, 2.0)
    );
    let heard = fake.heard();
    let body: serde_json::Value = serde_json::from_slice(&heard.last().ok_or("rien")?.body)?;
    assert_eq!(body["id"], "vxEpIZ3yQ3nyRWz2J3Jr");
    Ok(())
}

#[tokio::test]
async fn the_followers_of_a_youtube_channel_may_come_as_text() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let social = r#"{"youtube": {"analytics": {"subscriberCount": "67", "views": 1200}}}"#;
    fake.route("POST", "/analytics/social", vec![json(200, social)]);
    let audience = ayrshare.audience(&key, &account("youtube", None)).await?;
    assert!((audience.followers - 67.0).abs() < f64::EPSILON);
    Ok(())
}
