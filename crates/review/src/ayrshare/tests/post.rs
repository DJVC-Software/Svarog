//! Publier par Ayrshare sur le faux serveur : une vidéo `YouTube` et son
//! titre, le compte nommé par son `linkedAccountId`, un créneau, la story
//! Instagram, un réseau non relié, et la suppression.

use super::{account, served};
use crate::connector::{Connector, Draft};
use crate::publish::{Asset, Kind, Media, Request};
use crate::web::fake::{Heard, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Le corps de la première requête reçue.
fn first(heard: &[Heard]) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(
        &heard.first().ok_or("rien reçu")?.body,
    )?)
}

/// La réponse d'un post programmé, d'après l'exemple de la documentation.
const SCHEDULED: &str = r#"{"status": "scheduled", "scheduleDate": "2027-01-02T09:00:00Z",
  "id": "IUiaqFkQP96UJJXYjRpv", "refId": "9abf1426d6ce9122effdeeddfdfdfd", "post": "Le film"}"#;

#[tokio::test]
async fn a_youtube_video_goes_with_its_title_and_its_link() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let sent = r#"{"status": "success", "errors": [], "postIds": [{"status": "success",
        "id": "RWJMpOUGicU", "platform": "youtube", "postUrl": "https://youtu.be/RWJMpOUGicU"}],
        "id": "RVJ0XbkFnUKjpmhFDiJk"}"#;
    fake.route("POST", "/post", vec![json(200, sent)]);
    let request = Request {
        caption: "Le film du dimanche\n#svarog".into(),
        ..Request::default()
    };
    let youtube = account("youtube", None);
    let assets: Vec<Asset> = vec![(Media::Video, "https://svarog.example/film.mp4".into())];
    let draft = Draft {
        account: &youtube,
        request: &request,
        assets: &assets,
    };
    assert_eq!(ayrshare.publish(&key, draft).await?, "RVJ0XbkFnUKjpmhFDiJk");
    let body = first(&fake.heard())?;
    assert_eq!(body["platforms"], serde_json::json!(["youtube"]));
    assert_eq!(
        body["mediaUrls"],
        serde_json::json!(["https://svarog.example/film.mp4"])
    );
    assert_eq!(body["isVideo"], true);
    assert_eq!(body["youTubeOptions"]["title"], "Le film du dimanche");
    assert!(body.get("linkedAccountIds").is_none());
    Ok(())
}

#[tokio::test]
async fn a_slot_and_the_linked_account_are_sent() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    fake.route("POST", "/post", vec![json(200, SCHEDULED)]);
    let request = Request {
        kind: Kind::Story,
        when: Some(1_798_880_400),
        ..Request::default()
    };
    let instagram = account("instagram", Some("k9LmN2oPq4RsT6uV8wXy"));
    let assets: Vec<Asset> = vec![(Media::Image, "https://svarog.example/a.jpg".into())];
    let draft = Draft {
        account: &instagram,
        request: &request,
        assets: &assets,
    };
    assert_eq!(ayrshare.publish(&key, draft).await?, "IUiaqFkQP96UJJXYjRpv");
    let body = first(&fake.heard())?;
    assert_eq!(body["scheduleDate"], "2027-01-02T09:00:00Z");
    assert_eq!(
        body["linkedAccountIds"],
        serde_json::json!({ "instagram": "k9LmN2oPq4RsT6uV8wXy" })
    );
    assert_eq!(body["instagramOptions"]["stories"], true);
    Ok(())
}

#[tokio::test]
async fn an_unlinked_network_is_refused_with_the_reason_of_ayrshare() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let unlinked = r#"{"status": "error", "errors": [{"action": "post", "status": "error",
        "code": 156, "message": "Youtube does not seem to be linked with Ayrshare.",
        "platform": "youtube"}], "postIds": [], "id": "0OGBzZssN5hxy8dMSRaD"}"#;
    fake.route("POST", "/post", vec![json(400, unlinked)]);
    let request = Request::default();
    let youtube = account("youtube", None);
    let draft = Draft {
        account: &youtube,
        request: &request,
        assets: &[],
    };
    let refused = ayrshare
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Ayrshare refuse la requête : Youtube does not seem to be linked with Ayrshare.")
    );
    Ok(())
}

#[tokio::test]
async fn a_story_goes_nowhere_but_instagram() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let request = Request {
        kind: Kind::Story,
        ..Request::default()
    };
    let facebook = account("facebook", None);
    let draft = Draft {
        account: &facebook,
        request: &request,
        assets: &[],
    };
    let refused = ayrshare
        .publish(&key, draft)
        .await
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("Ayrshare refuse la requête : pas de story sur facebook")
    );
    assert!(fake.heard().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_post_is_deleted_by_its_id_and_an_unknown_one_said_so() -> TestResult {
    let (fake, ayrshare, key) = served().await?;
    let missing = r#"{"action": "delete", "status": "error", "code": 114,
        "message": "Delete id not found.", "id": "IdpUOyihLEpIx0d0N9mI"}"#;
    fake.route("DELETE", "/post", vec![json(400, missing)]);
    let refused = ayrshare.delete(&key, "IdpUOyihLEpIx0d0N9mI").await.err();
    assert_eq!(
        refused.map(|error| error.to_string()).as_deref(),
        Some("Ayrshare refuse la requête : Delete id not found.")
    );
    let body = first(&fake.heard())?;
    assert_eq!(body["id"], "IdpUOyihLEpIx0d0N9mI");
    Ok(())
}
