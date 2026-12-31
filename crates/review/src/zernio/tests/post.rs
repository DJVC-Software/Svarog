//! Publier sur Zernio par le faux serveur : tout de suite ou à l'heure
//! dite, les fichiers par leur lien public, la story, le refus d'un
//! paiement manquant, et la suppression d'un post programmé.

use super::{error, served};
use crate::buffer::Account;
use crate::connector::{Connector, Draft};
use crate::publish::{Asset, Kind, Media, Request};
use crate::web::fake::{Heard, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// La réponse 201 de `POST /posts`, réduite à ce que l'exemple garde.
const CREATED: &str = r#"{"id": "65f1c0a9e2b5af0012ab34cd", "status": "scheduled",
  "content": "Le film", "scheduledFor": "2027-01-02T09:00:00.000Z", "platforms": []}"#;

/// Un compte `network` vu par Zernio.
fn account(network: &str) -> Account {
    Account {
        id: "zernio:64e1f0a9e2b5af0012ab34cd".into(),
        network: network.into(),
        ..Account::default()
    }
}

/// Le corps de la première requête reçue.
fn first(heard: &[Heard]) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(
        &heard.first().ok_or("rien reçu")?.body,
    )?)
}

#[tokio::test]
async fn a_video_is_published_now_from_its_public_link() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("POST", "/posts", vec![json(202, CREATED)]);
    let request = Request {
        caption: "Le film".into(),
        ..Request::default()
    };
    let account = account("youtube");
    let assets: Vec<Asset> = vec![(Media::Video, "https://svarog.example/film.mp4".into())];
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &assets,
    };
    assert_eq!(
        zernio.publish(&key, draft).await?,
        "65f1c0a9e2b5af0012ab34cd"
    );
    let heard = fake.heard();
    let body = first(&heard)?;
    assert_eq!(body["publishNow"], true);
    assert_eq!(body["content"], "Le film");
    assert_eq!(
        body["mediaItems"],
        serde_json::json!([{ "type": "video", "url": "https://svarog.example/film.mp4" }])
    );
    assert_eq!(
        body["platforms"],
        serde_json::json!([{ "platform": "youtube", "accountId": "64e1f0a9e2b5af0012ab34cd" }])
    );
    let idempotency = heard[0].header("idempotency-key").unwrap_or_default();
    assert_eq!(idempotency.len(), 32);
    Ok(())
}

#[tokio::test]
async fn a_slot_is_sent_as_scheduled_for() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("POST", "/posts", vec![json(201, CREATED)]);
    let request = Request {
        kind: Kind::Text,
        caption: "Bientôt".into(),
        when: Some(1_798_880_400),
        ..Request::default()
    };
    let account = account("twitter");
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    zernio.publish(&key, draft).await?;
    let body = first(&fake.heard())?;
    assert_eq!(body["scheduledFor"], "2027-01-02T09:00:00Z");
    assert!(body.get("publishNow").is_none());
    Ok(())
}

#[tokio::test]
async fn a_story_goes_to_instagram_and_nowhere_it_does_not_exist() -> TestResult {
    let (fake, zernio, key) = served().await?;
    fake.route("POST", "/posts", vec![json(201, CREATED)]);
    let request = Request {
        kind: Kind::Story,
        ..Request::default()
    };
    let assets: Vec<Asset> = vec![(Media::Image, "https://svarog.example/a.jpg".into())];
    let instagram = account("instagram");
    let draft = Draft {
        account: &instagram,
        request: &request,
        assets: &assets,
    };
    zernio.publish(&key, draft).await?;
    let body = first(&fake.heard())?;
    assert_eq!(
        body["platforms"][0]["platformOptions"]["contentType"],
        "story"
    );
    let twitter = account("twitter");
    let draft = Draft {
        account: &twitter,
        request: &request,
        assets: &assets,
    };
    let refused = zernio
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Zernio refuse la requête : pas de story sur twitter")
    );
    assert_eq!(fake.heard().len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_missing_payment_is_refused_with_the_reason_of_zernio() -> TestResult {
    let (fake, zernio, key) = served().await?;
    let unpaid = error(
        "payment_required",
        "Add a payment method to connect a third account",
    );
    fake.route("POST", "/posts", vec![json(402, &unpaid)]);
    let request = Request::default();
    let account = account("tiktok");
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    let refused = zernio
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Zernio refuse la requête : Add a payment method to connect a third account")
    );
    Ok(())
}

#[tokio::test]
async fn a_scheduled_post_is_deleted_by_its_id() -> TestResult {
    let (fake, zernio, key) = served().await?;
    let deleted = r#"{"id": "65f1c0a9e2b5af0012ab34cd", "deleted": true}"#;
    fake.route(
        "DELETE",
        "/posts/65f1c0a9e2b5af0012ab34cd",
        vec![json(200, deleted)],
    );
    zernio.delete(&key, "65f1c0a9e2b5af0012ab34cd").await?;
    let heard = fake.heard();
    assert_eq!(
        heard.first().map(|heard| heard.method.as_str()),
        Some("DELETE")
    );
    Ok(())
}
