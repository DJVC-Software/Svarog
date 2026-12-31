//! Le corps d'un post pour Buffer (SV-372), repris de `corps` du client
//! Buffer du site : programmé à l'heure dite, sinon parti aussitôt. Une
//! story ne va pas dans le fil ; sur `TikTok`, seule une vidéo se déclare
//! générée par IA. Un texte part avec une liste de fichiers vide, que
//! Buffer exige quand même.

use serde_json::{Value, json};

use super::request::{Kind, Media, Request};
use crate::buffer::{Account, rfc3339};

/// Un fichier tel que Buffer va le chercher : ce qu'il est, et son lien.
pub(crate) type Asset = (Media, String);

/// Le corps de `request` pour `account`, avec `assets` dans l'ordre.
pub(crate) fn create(account: &Account, request: &Request, assets: &[Asset]) -> Value {
    let video = assets.iter().any(|(media, _)| *media == Media::Video);
    let assets: Vec<Value> = assets
        .iter()
        .map(|(media, url)| match media {
            Media::Video => json!({ "video": { "url": url } }),
            Media::Image => json!({ "image": { "url": url } }),
        })
        .collect();
    let ai = request.ai;
    let metadata = match account.network.as_str() {
        "instagram" => json!({ "instagram": {
            "type": request.kind.wire(),
            "shouldShareToFeed": request.kind != Kind::Story,
            "isAiGenerated": ai } }),
        "tiktok" if video => json!({ "tiktok": { "isAiGenerated": ai } }),
        "twitter" => json!({ "twitter": { "isAiGenerated": ai } }),
        _ => Value::Null,
    };
    let mut body = json!({
        "channelId": account.id, "text": request.caption, "assets": assets,
        "metadata": metadata, "schedulingType": "automatic", "needsApproval": false,
        "mode": "shareNow",
    });
    if let Some(when) = request.when {
        body["mode"] = json!("customScheduled");
        body["dueAt"] = json!(rfc3339(when));
    }
    body
}
