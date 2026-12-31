//! Ce que Diffusion lit d'Ayrshare : l'historique des posts
//! (`GET /history`), qui fait la file, et les chiffres d'un post parti
//! (`POST /analytics/post`) et d'un compte (`POST /analytics/social`).
//! Les chiffres d'un post se demandent un par un : la relève s'arrête
//! aux plus récents.

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::api::Api;
use super::roster::{network, theirs};
use crate::buffer::paris::parse;
use crate::buffer::{Account, Harvest, Media, Post, Sheet};
use crate::connector::{Audience, Fault};
use crate::publish::Queued;
use crate::web::Ask;

/// Les posts dont on relève les chiffres, au plus, à chaque relève.
const POSTS_MAX: usize = 30;
/// Les noms qu'Ayrshare donne à chaque compteur, selon le réseau.
const COUNTERS: [(&str, &[&str]); 5] = [
    (
        "views",
        &[
            "views",
            "videoViews",
            "playsCount",
            "viewsCount",
            "mediaView",
        ],
    ),
    ("likes", &["likes", "likeCount"]),
    ("comments", &["comments", "commentsCount"]),
    ("shares", &["shares", "sharesCount", "shareCount"]),
    ("saves", &["savedCount"]),
];

/// Les 100 derniers posts des `days` derniers jours (tous pour 0), du
/// statut `status` s'il est dit.
async fn history(
    api: &Api,
    key: &SecretString,
    days: u32,
    status: Option<&str>,
) -> Result<Vec<Value>, Fault> {
    let mut ask = Ask::get("/history");
    ask.query.push(("lastDays", days.to_string()));
    ask.query.push(("limit", "100".to_owned()));
    ask.query
        .extend(status.map(|status| ("status", status.to_owned())));
    let read = api.history(key, ask).await?;
    Ok(read["history"].as_array().cloned().unwrap_or_default())
}

/// L'instant d'un post : son créneau, en chaîne ou en objet `utc`, ou sa
/// création.
fn at(item: &Value) -> Option<i64> {
    let slot = &item["scheduleDate"];
    let slot = slot.as_str().or_else(|| slot["utc"].as_str());
    slot.or_else(|| item["created"].as_str()).and_then(parse)
}

/// Le compte de `known` sur le réseau Ayrshare `platform`.
fn on<'a>(known: &'a [Account], platform: &str) -> Option<&'a Account> {
    known.iter().find(|account| theirs(account).0 == platform)
}

/// La file : les posts des 30 derniers jours, une ligne par réseau.
pub(super) async fn queue(
    api: &Api,
    key: &SecretString,
    known: &[Account],
) -> Result<Vec<Queued>, Fault> {
    let mut queue = Vec::new();
    for item in history(api, key, 30, None).await? {
        let status = match item["status"].as_str().unwrap_or_default() {
            "success" => "sent",
            "error" => "error",
            "processing" => "sending",
            "awaiting approval" => "needs_approval",
            "pending" | "paused" => "scheduled",
            _ => continue,
        };
        for platform in item["platforms"].as_array().into_iter().flatten() {
            let Some(account) = platform.as_str().and_then(|platform| on(known, platform)) else {
                continue;
            };
            queue.push(queued(&item, account, status));
        }
    }
    Ok(queue)
}

/// Le post `item` sur `account`, dans l'état `status`.
fn queued(item: &Value, account: &Account, status: &str) -> Queued {
    let platform = theirs(account).0;
    let sent = item["postIds"]
        .as_array()
        .and_then(|ids| ids.iter().find(|id| id["platform"] == platform.as_str()));
    let text = |value: Option<&Value>, name: &str| {
        value
            .and_then(|value| value[name].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let error = item["errors"].as_array().and_then(|errors| errors.first());
    Queued {
        id: text(Some(item), "id"),
        channel: account.id.clone(),
        status: status.to_owned(),
        text: text(Some(item), "post"),
        link: text(sent, "postUrl"),
        reason: text(error, "message"),
        at: at(item),
        key: 0,
        connector: String::new(),
    }
}

/// Les posts partis depuis `since` (secondes Unix), avec leurs chiffres.
pub(super) async fn posts(
    api: &Api,
    key: &SecretString,
    known: &[Account],
    since: i64,
) -> Result<Vec<Post>, Fault> {
    let sent = history(api, key, 0, Some("success")).await?;
    let recent = sent
        .iter()
        .filter(|item| item["status"] == "success" && at(item).is_some_and(|at| at >= since));
    let mut posts = Vec::new();
    for item in recent.take(POSTS_MAX) {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        let body = json!({ "id": id });
        let read: Value = api
            .call(key, Ask::json(Method::POST, "/analytics/post", body))
            .await?;
        for (platform, figures) in read.as_object().into_iter().flatten() {
            if let Some(account) = on(known, platform).filter(|_| figures["analytics"].is_object())
            {
                posts.push(post(item, account, figures));
            }
        }
    }
    Ok(posts)
}

/// Le post `item` sur `account`, et ses chiffres.
fn post(item: &Value, account: &Account, figures: &Value) -> Post {
    let analytics = &figures["analytics"];
    let counts: Vec<(String, f64)> = COUNTERS
        .iter()
        .filter_map(|(ours, names)| {
            let value = names.iter().find_map(|name| analytics[*name].as_f64())?;
            Some(((*ours).to_owned(), value))
        })
        .collect();
    let video = item["postIds"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|id| id["isVideo"] == true);
    Post {
        account: account.id.clone(),
        at: at(item).unwrap_or_default(),
        harvest: Harvest::of_post(&counts),
        sheet: Sheet {
            id: item["id"].as_str().unwrap_or_default().to_owned(),
            text: item["post"].as_str().unwrap_or_default().to_owned(),
            link: figures["postUrl"].as_str().unwrap_or_default().to_owned(),
            media: if video { Media::Video } else { Media::Unknown },
        },
    }
}

/// Les abonnés de `account` : `followersCount`, ou les abonnés d'une
/// chaîne `YouTube`, qu'Ayrshare rend parfois en chaîne.
pub(super) async fn audience(
    api: &Api,
    key: &SecretString,
    account: &Account,
) -> Result<Audience, Fault> {
    let (platform, linked) = theirs(account);
    let mut body = json!({ "platforms": [platform] });
    if let Some(linked) = linked {
        body["linkedAccountIds"] = json!({ platform.as_str(): linked });
    }
    let read: Value = api
        .call(key, Ask::json(Method::POST, "/analytics/social", body))
        .await?;
    let analytics = &read[&platform]["analytics"];
    let followers = ["followersCount", "subscriberCount", "fanCount"]
        .iter()
        .find_map(|name| {
            let value = &analytics[*name];
            value.as_f64().or_else(|| value.as_str()?.parse().ok())
        })
        .ok_or_else(|| {
            let name = network(&platform, false);
            Fault::Refused(format!(
                "Ayrshare ne rend pas les abonnés de ce compte {name}"
            ))
        })?;
    Ok(Audience { followers })
}
