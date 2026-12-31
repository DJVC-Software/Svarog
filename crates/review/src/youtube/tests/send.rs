//! Envoyer sur le faux Google : la session résumable ouverte avec la
//! fiche, le fichier par morceaux, la couverture en miniature, le
//! créneau, un fichier trop gros, et la suppression.

use std::path::PathBuf;

use super::served;
use crate::buffer::Account;
use crate::connector::{Connector, Draft, Fault};
use crate::publish::{Kind, Request};
use crate::web::fake::{Canned, Fake, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un dossier d'épreuve à soi, vidé.
fn folder(name: &str) -> std::io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(format!("svarog-youtube-{}-{name}", std::process::id()));
    let _absent = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// La session d'envoi que le faux Google ouvre.
fn session(fake: &Fake) {
    let opened = Canned {
        status: 200,
        headers: vec![(
            "location".into(),
            format!("{}/upload/session/abc", fake.address),
        )],
        body: String::new(),
    };
    fake.route("POST", "/upload/youtube/v3/videos", vec![opened]);
}

/// La saisie : une vidéo, sa légende, son créneau.
fn request(file: PathBuf, kind: Kind, when: Option<i64>) -> Request {
    Request {
        files: vec![file],
        kind,
        caption: "Le film\nTourné à Paris.".into(),
        when,
        ..Request::default()
    }
}

/// Ce que le faux Google a reçu pour ouvrir la session : sa fiche.
fn opened_sheet(
    fake: &Fake,
) -> Result<(serde_json::Value, Option<String>), Box<dyn std::error::Error>> {
    let heard = fake.heard();
    let start = heard
        .iter()
        .find(|heard| heard.path.starts_with("/upload/youtube/v3/videos"))
        .ok_or("aucune session")?;
    let length = start.header("x-upload-content-length").map(str::to_owned);
    Ok((serde_json::from_slice(&start.body)?, length))
}

#[tokio::test]
async fn a_video_goes_by_chunks_of_256_kib_multiples() -> TestResult {
    let (fake, youtube, key) = served().await?;
    session(&fake);
    let incomplete = Canned {
        status: 308,
        headers: vec![("range".into(), "bytes=0-8388607".into())],
        body: String::new(),
    };
    fake.route(
        "PUT",
        "/upload/session/abc",
        vec![incomplete, json(201, r#"{"id": "v-new"}"#)],
    );
    let film = folder("morceaux")?.join("rendu.mp4");
    std::fs::write(&film, vec![7_u8; 8 * 1024 * 1024 + 10])?;
    let request = request(film, Kind::Post, None);
    let account = Account::default();
    let draft = Draft {
        account: &account,
        request: &request,
        assets: &[],
    };
    assert_eq!(youtube.publish(&key, draft).await?, "v-new");
    let heard = fake.heard();
    let ranges: Vec<_> = heard
        .iter()
        .filter_map(|heard| heard.header("content-range"))
        .collect();
    assert_eq!(
        ranges,
        ["bytes 0-8388607/8388618", "bytes 8388608-8388617/8388618"]
    );
    assert_eq!(opened_sheet(&fake)?.1.as_deref(), Some("8388618"));
    Ok(())
}

#[tokio::test]
async fn the_cover_of_the_export_becomes_the_thumbnail() -> TestResult {
    let (fake, youtube, key) = served().await?;
    session(&fake);
    fake.route(
        "PUT",
        "/upload/session/abc",
        vec![json(201, r#"{"id": "v-new"}"#)],
    );
    fake.route(
        "POST",
        "/upload/youtube/v3/thumbnails/set",
        vec![json(200, r#"{"items": []}"#)],
    );
    let folder = folder("couverture")?;
    let film = folder.join("rendu.mp4");
    std::fs::write(&film, b"film")?;
    std::fs::write(folder.join("rendu.cover.png"), b"png de couverture")?;
    let request = request(film, Kind::Post, None);
    let account = Account::default();
    youtube
        .publish(
            &key,
            Draft {
                account: &account,
                request: &request,
                assets: &[],
            },
        )
        .await?;
    let heard = fake.heard();
    let thumbnail = heard.iter().find(|heard| {
        heard
            .path
            .starts_with("/upload/youtube/v3/thumbnails/set?videoId=v-new")
    });
    assert_eq!(
        thumbnail.map(|heard| heard.body.as_slice()),
        Some(&b"png de couverture"[..])
    );
    Ok(())
}

#[tokio::test]
async fn a_scheduled_short_is_private_until_its_hour() -> TestResult {
    let (fake, youtube, key) = served().await?;
    session(&fake);
    fake.route(
        "PUT",
        "/upload/session/abc",
        vec![json(200, r#"{"id": "v-short"}"#)],
    );
    let film = folder("short")?.join("court.mp4");
    std::fs::write(&film, b"film court")?;
    let request = request(film, Kind::Reel, Some(1_798_880_400));
    let account = Account::default();
    youtube
        .publish(
            &key,
            Draft {
                account: &account,
                request: &request,
                assets: &[],
            },
        )
        .await?;
    let heard = fake.heard();
    let start = heard
        .iter()
        .find(|heard| heard.path.starts_with("/upload/youtube/v3/videos"))
        .ok_or("aucune session")?;
    let sheet: serde_json::Value = serde_json::from_slice(&start.body)?;
    assert_eq!(sheet["status"]["privacyStatus"], "private");
    assert_eq!(sheet["status"]["publishAt"], "2027-01-02T09:00:00Z");
    assert_eq!(
        sheet["snippet"]["description"],
        "Tourné à Paris.\n\n#Shorts"
    );
    assert!(
        fake.heard()
            .iter()
            .all(|heard| !heard.path.contains("thumbnails"))
    );
    Ok(())
}

#[tokio::test]
async fn a_file_too_big_is_refused_with_its_reason() -> TestResult {
    let (fake, youtube, key) = served().await?;
    session(&fake);
    fake.route("PUT", "/upload/session/abc", vec![json(413, "")]);
    let film = folder("gros")?.join("gros.mp4");
    std::fs::write(&film, b"trop gros")?;
    let request = request(film, Kind::Post, None);
    let account = Account::default();
    let refused = youtube
        .publish(
            &key,
            Draft {
                account: &account,
                request: &request,
                assets: &[],
            },
        )
        .await;
    assert_eq!(
        refused.err().map(|error| error.to_string()).as_deref(),
        Some("YouTube refuse la requête : fichier trop gros pour YouTube")
    );
    Ok(())
}

#[tokio::test]
async fn a_text_is_refused_before_any_upload() -> TestResult {
    let (fake, youtube, key) = served().await?;
    let request = Request {
        kind: Kind::Text,
        caption: "Bonjour".into(),
        ..Request::default()
    };
    let account = Account::default();
    let refused = youtube
        .publish(
            &key,
            Draft {
                account: &account,
                request: &request,
                assets: &[],
            },
        )
        .await;
    assert!(matches!(
        refused.err().map(|error| error.fault),
        Some(Fault::Refused(_))
    ));
    assert!(
        fake.heard()
            .iter()
            .all(|heard| !heard.path.starts_with("/upload"))
    );
    Ok(())
}

#[tokio::test]
async fn a_video_is_deleted_by_its_id() -> TestResult {
    let (fake, youtube, key) = served().await?;
    fake.route(
        "DELETE",
        "/youtube/v3/videos?id=v-prog",
        vec![json(204, "")],
    );
    youtube.delete(&key, "v-prog").await?;
    assert!(fake.heard().iter().any(|heard| heard.method == "DELETE"));
    Ok(())
}

#[test]
fn the_caption_gives_the_title_and_the_description() {
    let request = request(PathBuf::from("rendu.mp4"), Kind::Post, None);
    let sheet = crate::youtube::upload::sheet(&request, &request.files[0]);
    assert_eq!(sheet["snippet"]["title"], "Le film");
    assert_eq!(sheet["snippet"]["description"], "Tourné à Paris.");
    assert_eq!(sheet["status"]["privacyStatus"], "public");
}
