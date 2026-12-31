//! Les chiffres qu'Upload-Post relève : ceux de chaque envoi parti
//! (`GET /api/uploadposts/post-analytics/{request_id}`), trouvé dans
//! l'historique, et les abonnés d'un compte (`GET /api/analytics/{profil}`).
//! Une requête par envoi : la relève s'arrête aux plus récents.

use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::api::Api;
use super::read::{ours, theirs};
use super::wire::{History, Row};
use crate::buffer::paris::parse;
use crate::buffer::{Account, Harvest, Media, Post, Sheet};
use crate::connector::{Audience, Fault};
use crate::web::Ask;

/// Les pages d'historique lues au plus, de 100 lignes.
const PAGES: usize = 3;
/// Les envois dont on relève les chiffres, au plus, à chaque relève.
const POSTS_MAX: usize = 30;

/// Les envois partis depuis `since` sur les comptes connus, avec leurs
/// chiffres.
pub(super) async fn posts(
    api: &Api,
    key: &SecretString,
    known: &[Account],
    since: i64,
) -> Result<Vec<Post>, Fault> {
    let mut posts = Vec::new();
    for row in sent(api, key, since).await? {
        if posts.len() == POSTS_MAX {
            break;
        }
        let account = ours(&row.profile_username, &row.platform);
        if !known.iter().any(|known| known.id == account) {
            continue;
        }
        posts.push(post(api, key, &row, account).await?);
    }
    Ok(posts)
}

/// Les lignes réussies de l'historique depuis `since`, de la plus récente
/// à la plus ancienne.
async fn sent(api: &Api, key: &SecretString, since: i64) -> Result<Vec<Row>, Fault> {
    let mut rows = Vec::new();
    for page in 1..=PAGES {
        let mut ask = Ask::get("/api/uploadposts/history");
        ask.query = vec![("page", page.to_string()), ("limit", "100".to_owned())];
        let read: History = api.call(key, ask).await?;
        let full = read.history.len() == 100;
        for row in read.history {
            if parse(&row.upload_timestamp).unwrap_or_default() < since {
                return Ok(rows);
            }
            if row.success && row.request_id.is_some() {
                rows.push(row);
            }
        }
        if !full {
            break;
        }
    }
    Ok(rows)
}

/// L'envoi `row` et ses chiffres, rangé sous `account`.
async fn post(api: &Api, key: &SecretString, row: &Row, account: String) -> Result<Post, Fault> {
    let id = row.request_id.clone().unwrap_or_default();
    let mut ask = Ask::get(format!("/api/uploadposts/post-analytics/{id}"));
    ask.query.push(("platform", row.platform.clone()));
    let read: Value = api.call(key, ask).await?;
    let metrics = &read["platforms"][&row.platform]["post_metrics"];
    let counts: Vec<(String, f64)> = ["views", "likes", "comments", "shares", "saves"]
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), metrics[*name].as_f64()?)))
        .collect();
    let link = row.post_url.clone().filter(|url| url.starts_with("http"));
    Ok(Post {
        account,
        at: parse(&row.upload_timestamp).unwrap_or_default(),
        harvest: Harvest::of_post(&counts),
        sheet: Sheet {
            id,
            text: row.post_title.clone().unwrap_or_default(),
            link: link.unwrap_or_default(),
            media: match row.media_type.as_str() {
                "video" => Media::Video,
                "photo" => Media::Image,
                "text" => Media::Text,
                _ => Media::Unknown,
            },
        },
    })
}

/// Les abonnés de `account`.
pub(super) async fn audience(
    api: &Api,
    key: &SecretString,
    account: &Account,
) -> Result<Audience, Fault> {
    let (profile, platform) = theirs(account);
    let mut ask = Ask::get(format!("/api/analytics/{profile}"));
    ask.query.push(("platforms", platform.clone()));
    let read: Value = api.call(key, ask).await?;
    let followers = read[&platform]["followers"].as_f64().ok_or_else(|| {
        Fault::Refused(format!(
            "Upload-Post ne relève pas les abonnés de {platform}"
        ))
    })?;
    Ok(Audience { followers })
}
