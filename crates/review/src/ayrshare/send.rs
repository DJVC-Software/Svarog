//! Un post envoyé à Ayrshare (`POST /post`) : le texte, les fichiers par
//! leur lien public sur le site Svarog (`mediaUrls`), le créneau en
//! `scheduleDate` UTC, le compte par son `linkedAccountId` quand Ayrshare
//! l'a donné. `YouTube` exige un titre, une story n'existe que sur
//! Instagram.

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::api::{Api, said};
use super::roster::theirs;
use crate::buffer::rfc3339;
use crate::connector::{Draft, Fault};
use crate::publish::{Kind, Media};
use crate::web::Ask;

/// Le titre d'une vidéo `YouTube`, au plus.
const YOUTUBE_TITLE: usize = 100;

/// Le corps de `POST /post` pour `draft`.
fn body(draft: Draft<'_>) -> Result<Value, Fault> {
    let (platform, linked) = theirs(draft.account);
    let request = draft.request;
    let urls: Vec<&str> = draft.assets.iter().map(|(_, url)| url.as_str()).collect();
    let mut body = json!({ "post": request.caption, "platforms": [platform] });
    if !urls.is_empty() {
        body["mediaUrls"] = json!(urls);
    }
    if draft.assets.iter().any(|(media, _)| *media == Media::Video) {
        body["isVideo"] = json!(true);
    }
    if let Some(linked) = linked {
        body["linkedAccountIds"] = json!({ platform.as_str(): linked });
    }
    if let Some(when) = request.when {
        body["scheduleDate"] = json!(rfc3339(when));
    }
    match (request.kind, platform.as_str()) {
        (Kind::Story, "instagram") => body["instagramOptions"] = json!({ "stories": true }),
        (Kind::Story, other) => return Err(Fault::Refused(format!("pas de story sur {other}"))),
        (_, "youtube") => {
            let line = request.caption.lines().next().unwrap_or_default();
            let title: String = line.chars().take(YOUTUBE_TITLE).collect();
            body["youTubeOptions"] = json!({ "title": title });
        }
        _ => {}
    }
    Ok(body)
}

/// Publie ou programme `draft` ; rend l'identifiant Ayrshare du post, ou
/// ce que le réseau refuse.
pub(super) async fn send(api: &Api, key: &SecretString, draft: Draft<'_>) -> Result<String, Fault> {
    let ask = Ask::json(Method::POST, "/post", body(draft)?);
    let sent: Value = api.call(key, ask).await?;
    if sent["status"] == "error" {
        return Err(Fault::Refused(
            said(&sent).unwrap_or_else(|| "post refusé par le réseau".into()),
        ));
    }
    Ok(sent["id"].as_str().unwrap_or_default().to_owned())
}
