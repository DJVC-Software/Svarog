//! La fiche de chaque post (SV-435) : identifiant, texte, hashtags, lien
//! et nature du média, lus de Buffer ; la relève qui se rabat sur la
//! requête sans fiche quand Buffer en refuse un champ.

use serde_json::{Value, json};

use super::{Fake, query_of};
use crate::buffer::port::BufferError;
use crate::buffer::survey::{Media, Sheet};

const NOW: i64 = 1_800_000_000;

/// Un Buffer d'un compte et d'un post, dont le nœud est `node` ; il
/// refuse toute requête qui demande `externalLink` si `strict`.
fn one(node: Value, strict: bool) -> Fake {
    Fake::new(move |_key, body: &Value| {
        let query = body["query"].as_str().unwrap_or_default();
        if strict && query.contains("externalLink") {
            return Err(BufferError::Refused(
                "Cannot query field \"externalLink\"".into(),
            ));
        }
        // Buffer ne rend que les champs demandés.
        let node = if query.contains("externalLink") {
            node.clone()
        } else {
            json!({ "channelId": node["channelId"], "sentAt": node["sentAt"],
                "metrics": node["metrics"] })
        };
        Ok(match query_of(body) {
            "posts" => json!({ "posts": { "edges": [{ "node": node }] } }),
            "channels" => json!({ "channels": [{ "id": "tt", "service": "tiktok" }] }),
            _ => json!({ "account": { "organizations": [{ "id": "org" }] } }),
        })
    })
}

/// Le nœud d'un post vidéo complet.
fn full() -> Value {
    json!({ "id": "p-42", "channelId": "tt", "sentAt": "2027-01-15T08:00:00Z",
        "text": "Arrête de rater tes pâtes ! #Cuisine #astuce, #cuisine",
        "externalLink": "https://www.tiktok.com/@moi/video/42",
        "assets": [{ "type": "video", "mimeType": "video/mp4" }],
        "metrics": [{ "type": "views", "value": 10.0, "unit": "count" }] })
}

async fn surveyed(fake: Fake) -> Result<crate::buffer::Post, Box<dyn std::error::Error>> {
    let mut survey = super::surveyed(fake, &["k"], (0, NOW)).await;
    assert!(survey.failures.is_empty(), "{:?}", survey.failures);
    survey.posts.pop().ok_or_else(|| "aucun post".into())
}

#[tokio::test]
async fn a_survey_reads_the_sheet_of_each_post() -> Result<(), Box<dyn std::error::Error>> {
    let post = surveyed(one(full(), false)).await?;
    assert_eq!(post.sheet.id, "p-42");
    assert_eq!(post.sheet.link, "https://www.tiktok.com/@moi/video/42");
    assert_eq!(post.sheet.media, Media::Video);
    assert!(post.sheet.text.starts_with("Arrête"));
    Ok(())
}

#[tokio::test]
async fn a_refused_sheet_field_falls_back_to_the_counters_alone()
-> Result<(), Box<dyn std::error::Error>> {
    let post = surveyed(one(full(), true)).await?;
    assert_eq!(
        post.sheet,
        Sheet::default(),
        "la fiche manque, les chiffres restent"
    );
    assert!((post.harvest.views - 10.0).abs() < 1e-9);
    Ok(())
}

#[tokio::test]
async fn the_media_of_a_post_is_told_by_its_assets() -> Result<(), Box<dyn std::error::Error>> {
    let cases = [
        (json!([{ "type": "image" }]), Media::Image),
        (
            json!([{ "mimeType": "video/quicktime" }, { "type": "image" }]),
            Media::Video,
        ),
        (json!([]), Media::Text),
        (Value::Null, Media::Unknown),
    ];
    for (assets, media) in cases {
        let mut node = full();
        node["assets"] = assets;
        assert_eq!(surveyed(one(node, false)).await?.sheet.media, media);
    }
    Ok(())
}

#[test]
fn hashtags_are_read_from_the_text_lowercase_and_once() {
    let sheet = Sheet {
        text: "Arrête de rater tes pâtes ! #Cuisine #astuce, #cuisine #été2027 # #_".into(),
        ..Sheet::default()
    };
    assert_eq!(sheet.hashtags(), ["cuisine", "astuce", "été2027"]);
}

#[test]
fn a_cache_written_before_the_sheet_reads_with_an_empty_sheet()
-> Result<(), Box<dyn std::error::Error>> {
    let old = r#"{"account":"tt","at":1,"harvest":{"posts":1,"views":3.0,"reactions":0.0,"comments":0.0,"shares":0.0,"saves":0.0}}"#;
    let post: crate::buffer::Post = serde_json::from_str(old)?;
    assert_eq!(post.sheet, Sheet::default());
    Ok(())
}
