//! Un envoi à Upload-Post : une vidéo par `POST /api/upload`, des images
//! par `POST /api/upload_photos`, un texte par `POST /api/upload_text`,
//! en JSON, les fichiers par leur lien public sur le site Svarog. Le
//! créneau part en `scheduled_date`, en UTC.

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::api::Api;
use super::read::theirs;
use crate::buffer::rfc3339;
use crate::connector::{Draft, Fault};
use crate::publish::{Kind, Media};
use crate::web::Ask;

/// Le titre d'une vidéo `YouTube`, au plus.
const YOUTUBE_TITLE: usize = 100;

/// La route et le corps de `draft`.
fn ask(draft: Draft<'_>) -> Result<Ask, Fault> {
    let (profile, platform) = theirs(draft.account);
    let request = draft.request;
    let mut body = json!({ "user": profile, "platform": [platform], "title": request.caption });
    let video = draft
        .assets
        .iter()
        .find(|(media, _)| *media == Media::Video);
    let path = match (video, draft.assets.is_empty()) {
        (Some((_, url)), _) => {
            body["video"] = json!(url);
            if platform == "youtube" {
                body["title"] = json!(headline(&request.caption));
                body["description"] = json!(request.caption);
            }
            "/api/upload"
        }
        (None, false) => {
            let photos: Vec<&str> = draft.assets.iter().map(|(_, url)| url.as_str()).collect();
            body["photos"] = json!(photos);
            "/api/upload_photos"
        }
        (None, true) => "/api/upload_text",
    };
    if request.kind == Kind::Story {
        match platform.as_str() {
            "instagram" => body["media_type"] = json!("STORIES"),
            "facebook" => body["facebook_media_type"] = json!("STORIES"),
            other => return Err(Fault::Refused(format!("pas de story sur {other}"))),
        }
    }
    if request.ai {
        body["is_ai_generated"] = json!(true);
    }
    if let Some(when) = request.when {
        body["scheduled_date"] = json!(rfc3339(when));
    }
    Ok(Ask::json(Method::POST, path, body))
}

/// La première ligne de `caption`, à la longueur d'un titre `YouTube`.
fn headline(caption: &str) -> String {
    let line = caption.lines().next().unwrap_or_default();
    line.chars().take(YOUTUBE_TITLE).collect()
}

/// Envoie `draft` ; rend l'identifiant de la tâche (programmée) ou de la
/// requête (en cours), ou ce que le réseau refuse.
pub(super) async fn send(api: &Api, key: &SecretString, draft: Draft<'_>) -> Result<String, Fault> {
    let (_, platform) = theirs(draft.account);
    let sent: Value = api.call(key, ask(draft)?).await?;
    let result = &sent["results"][&platform];
    if result["success"].as_bool() == Some(false) {
        let why = result["error"]
            .as_str()
            .unwrap_or("envoi refusé par le réseau");
        return Err(Fault::Refused(why.to_owned()));
    }
    let id = ["job_id", "request_id"]
        .iter()
        .find_map(|name| sent[*name].as_str())
        .unwrap_or_default();
    Ok(id.to_owned())
}
