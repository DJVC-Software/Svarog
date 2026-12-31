//! Publier sur le faux serveur : les médias envoyés depuis le poste et
//! attendus jusqu'à leur traitement, le créneau, la suppression d'un post
//! programmé, et un fichier trop gros pour l'instance.

use std::path::PathBuf;

use super::served;
use crate::buffer::Account;
use crate::connector::{Connector, Draft, Fault};
use crate::publish::{Kind, Request};
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `POST /api/v2/media` encore en traitement (202), puis traité.
const PROCESSING: &str = r#"{"id": "22348641", "type": "video", "url": null}"#;
const PROCESSED: &str =
    r#"{"id": "22348641", "type": "video", "url": "https://files.mastodon.social/x.mp4"}"#;

/// Un fichier du poste, écrit pour l'épreuve.
fn file(name: &str) -> std::io::Result<PathBuf> {
    let path = std::env::temp_dir().join(format!("svarog-mastodon-{}-{name}", std::process::id()));
    std::fs::write(&path, b"octets du film")?;
    Ok(path)
}

/// La saisie : `caption`, `files`, à `when`.
fn request(files: Vec<PathBuf>, when: Option<i64>) -> Request {
    Request {
        files,
        kind: Kind::Reel,
        caption: "Le film".into(),
        when,
        ..Request::default()
    }
}

#[tokio::test]
async fn a_video_is_sent_from_the_computer_and_waited_for_before_the_post() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route("POST", "/api/v2/media", vec![json(202, PROCESSING)]);
    fake.route(
        "GET",
        "/api/v1/media/22348641",
        vec![json(206, PROCESSING), json(200, PROCESSED)],
    );
    fake.route(
        "POST",
        "/api/v1/statuses",
        vec![json(200, r#"{"id": "103254962155278888"}"#)],
    );
    let request = request(vec![file("film.mp4")?], None);
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    let id = mastodon.publish(&key, draft).await?;
    assert_eq!(id, "103254962155278888");
    let heard = fake.heard();
    let paths: Vec<&str> = heard.iter().map(|heard| heard.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/api/v2/media",
            "/api/v1/media/22348641",
            "/api/v1/media/22348641",
            "/api/v1/statuses"
        ]
    );
    let upload = String::from_utf8_lossy(&heard[0].body).into_owned();
    assert!(upload.contains("Content-Type: video/mp4") && upload.contains("octets du film"));
    let status: serde_json::Value = serde_json::from_slice(&heard[3].body)?;
    assert_eq!(status["media_ids"], serde_json::json!(["22348641"]));
    assert_eq!(status["status"], "Le film");
    assert!(status.get("scheduled_at").is_none());
    Ok(())
}

#[tokio::test]
async fn a_slot_is_sent_as_scheduled_at() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "POST",
        "/api/v1/statuses",
        vec![json(200, r#"{"id": "3221"}"#)],
    );
    let request = Request {
        kind: Kind::Text,
        ..request(Vec::new(), Some(1_798_880_400))
    };
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    assert_eq!(mastodon.publish(&key, draft).await?, "3221");
    let heard = fake.heard();
    let status: serde_json::Value =
        serde_json::from_slice(&heard.first().ok_or("rien reçu")?.body)?;
    assert_eq!(status["scheduled_at"], "2027-01-02T09:00:00Z");
    Ok(())
}

#[tokio::test]
async fn a_file_too_big_for_the_instance_is_refused_with_its_reason() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "POST",
        "/api/v2/media",
        vec![json(413, "<html>413 Request Entity Too Large</html>")],
    );
    let request = request(vec![file("gros.mp4")?], None);
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    let refused = mastodon
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Mastodon refuse la requête : fichier trop gros pour cette instance")
    );
    assert!(
        fake.heard()
            .iter()
            .all(|heard| heard.path != "/api/v1/statuses")
    );
    Ok(())
}

#[tokio::test]
async fn a_refused_status_says_the_reason_of_the_instance() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    let blank = r#"{"error": "Validation failed: Text can't be blank"}"#;
    fake.route("POST", "/api/v1/statuses", vec![json(422, blank)]);
    let request = Request {
        kind: Kind::Text,
        ..request(Vec::new(), None)
    };
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    let refused = mastodon
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.fault);
    assert_eq!(
        refused,
        Some(Fault::Refused(
            "Validation failed: Text can't be blank".into()
        ))
    );
    Ok(())
}

#[tokio::test]
async fn a_story_is_refused_before_any_request() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    let request = Request {
        kind: Kind::Story,
        ..request(Vec::new(), None)
    };
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    assert!(mastodon.publish(&key, draft).await.is_err());
    assert!(fake.heard().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_scheduled_post_is_deleted_by_its_id() -> TestResult {
    let (fake, mastodon, key) = served().await?;
    fake.route(
        "DELETE",
        "/api/v1/scheduled_statuses/3221",
        vec![json(200, "{}")],
    );
    mastodon.delete(&key, "3221").await?;
    let heard = fake.heard();
    assert_eq!(
        heard.first().map(|heard| heard.method.as_str()),
        Some("DELETE")
    );
    Ok(())
}
