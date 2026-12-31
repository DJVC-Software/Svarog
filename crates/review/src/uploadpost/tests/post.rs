//! Envoyer par Upload-Post sur le faux serveur : une vidéo `YouTube` et son
//! titre, des images, un texte programmé, la limite du mois, un réseau
//! fermé à l'offre gratuite, et l'annulation d'un envoi programmé.

use super::{account, served};
use crate::connector::{Connector, Draft, Fault};
use crate::publish::{Asset, Kind, Media, Request};
use crate::web::fake::{Heard, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Le corps de la première requête reçue, et son chemin.
fn first(heard: &[Heard]) -> Result<(String, serde_json::Value), Box<dyn std::error::Error>> {
    let heard = heard.first().ok_or("rien reçu")?;
    Ok((heard.path.clone(), serde_json::from_slice(&heard.body)?))
}

#[tokio::test]
async fn a_youtube_video_goes_by_its_link_with_a_title() -> TestResult {
    let (fake, upload, key) = served().await?;
    let done = r#"{"success": true, "results": {"youtube": {"success": true,
        "url": "https://youtube.com/watch?v=x"}}, "request_id": "req_9",
        "usage": {"count": 3, "limit": 10, "last_reset": "2026-12-01T10:00:00.000Z"}}"#;
    fake.route("POST", "/api/upload", vec![json(200, done)]);
    let request = Request {
        caption: "Le film du dimanche\n#svarog".into(),
        ..Request::default()
    };
    let youtube = account("youtube", "youtube");
    let assets: Vec<Asset> = vec![(Media::Video, "https://svarog.example/film.mp4".into())];
    let draft = Draft {
        account: &youtube,
        request: &request,
        assets: &assets,
    };
    assert_eq!(upload.publish(&key, draft).await?, "req_9");
    let (path, body) = first(&fake.heard())?;
    assert_eq!(path, "/api/upload");
    assert_eq!(body["user"], "your_platform_user_id_1");
    assert_eq!(body["platform"], serde_json::json!(["youtube"]));
    assert_eq!(body["video"], "https://svarog.example/film.mp4");
    assert_eq!(body["title"], "Le film du dimanche");
    assert_eq!(body["description"], "Le film du dimanche\n#svarog");
    Ok(())
}

#[tokio::test]
async fn images_go_to_upload_photos_and_x_by_its_own_name() -> TestResult {
    let (fake, upload, key) = served().await?;
    let done = r#"{"success": true, "results": {"x": {"success": true}}}"#;
    fake.route("POST", "/api/upload_photos", vec![json(200, done)]);
    let request = Request {
        kind: Kind::Carousel,
        ..Request::default()
    };
    let x = account("x", "twitter");
    let assets: Vec<Asset> = vec![
        (Media::Image, "https://svarog.example/a.jpg".into()),
        (Media::Image, "https://svarog.example/b.jpg".into()),
    ];
    let draft = Draft {
        account: &x,
        request: &request,
        assets: &assets,
    };
    upload.publish(&key, draft).await?;
    let (path, body) = first(&fake.heard())?;
    assert_eq!(path, "/api/upload_photos");
    assert_eq!(body["platform"], serde_json::json!(["x"]));
    assert_eq!(
        body["photos"],
        serde_json::json!([
            "https://svarog.example/a.jpg",
            "https://svarog.example/b.jpg"
        ])
    );
    Ok(())
}

#[tokio::test]
async fn a_scheduled_text_returns_its_job() -> TestResult {
    let (fake, upload, key) = served().await?;
    let planned = r#"{"success": true, "job_id": "scheduler_job_123",
        "scheduled_date": "2027-01-02T09:00:00Z"}"#;
    fake.route("POST", "/api/upload_text", vec![json(202, planned)]);
    let request = Request {
        kind: Kind::Text,
        caption: "Bientôt".into(),
        when: Some(1_798_880_400),
        ..Request::default()
    };
    let facebook = account("facebook", "facebook");
    let draft = Draft {
        account: &facebook,
        request: &request,
        assets: &[],
    };
    assert_eq!(upload.publish(&key, draft).await?, "scheduler_job_123");
    let (_, body) = first(&fake.heard())?;
    assert_eq!(body["scheduled_date"], "2027-01-02T09:00:00Z");
    Ok(())
}

#[tokio::test]
async fn the_monthly_limit_is_a_quota_and_a_closed_network_a_refusal() -> TestResult {
    let (fake, upload, key) = served().await?;
    let over = r#"{"success": false, "message": "This upload would exceed your monthly limit.",
        "usage": {"count": 10, "limit": 10, "last_reset": "..."}}"#;
    fake.route("POST", "/api/upload", vec![json(429, over)]);
    let request = Request::default();
    let tiktok = account("tiktok", "tiktok");
    let assets: Vec<Asset> = vec![(Media::Video, "https://svarog.example/film.mp4".into())];
    let draft = Draft {
        account: &tiktok,
        request: &request,
        assets: &assets,
    };
    let throttled = upload
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.fault);
    assert_eq!(throttled, Some(Fault::Throttled));
    let free = r#"{ "success": false, "message": "TikTok uploads are not available on the Free plan. Please upgrade to a paid plan." }"#;
    fake.route("POST", "/api/upload", vec![json(403, free)]);
    let refused = upload
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some(
            "Upload-Post refuse la requête : TikTok uploads are not available on the Free plan. Please upgrade to a paid plan."
        )
    );
    Ok(())
}

#[tokio::test]
async fn a_network_that_refuses_the_post_says_why() -> TestResult {
    let (fake, upload, key) = served().await?;
    let partial = r#"{"success": true, "results": {"linkedin": {"success": false,
        "error": "Expired access token"}}}"#;
    fake.route("POST", "/api/upload_text", vec![json(200, partial)]);
    let request = Request {
        kind: Kind::Text,
        ..Request::default()
    };
    let linkedin = account("linkedin", "linkedin");
    let draft = Draft {
        account: &linkedin,
        request: &request,
        assets: &[],
    };
    let refused = upload
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Upload-Post refuse la requête : Expired access token")
    );
    Ok(())
}

#[tokio::test]
async fn a_scheduled_job_is_cancelled_and_an_unknown_one_said_missing() -> TestResult {
    let (fake, upload, key) = served().await?;
    let cancelled = r#"{"success": true, "message": "Job j1 cancelled and assets deleted.",
        "credits_refunded": 2}"#;
    fake.route(
        "DELETE",
        "/api/uploadposts/schedule/j1",
        vec![json(200, cancelled)],
    );
    upload.delete(&key, "j1").await?;
    let missing = r#"{ "success": false, "error": "Job not found" }"#;
    fake.route(
        "DELETE",
        "/api/uploadposts/schedule/j2",
        vec![json(404, missing)],
    );
    let refused = upload
        .delete(&key, "j2")
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Upload-Post refuse la requête : Job not found")
    );
    Ok(())
}
