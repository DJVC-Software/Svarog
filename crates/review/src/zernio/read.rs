//! Ce que Diffusion lit de Zernio : les comptes reliés (`GET /accounts`),
//! les derniers posts et le sort de chaque destination (`GET /posts`), et
//! les chiffres des publications (`GET /metrics/posts`), que Zernio relève
//! lui-même sur chaque réseau.

use super::api::Api;
use super::wire::{Content, Leg, Linked, Page, Row, Sent};
use crate::buffer::paris::parse;
use crate::buffer::{Account, Harvest, Media, Post, Sheet, rfc3339};
use crate::connector::Fault;
use crate::publish::Queued;
use crate::web::Ask;
use svarog_platform::secret::SecretString;

/// L'identifiant du connecteur, qui préfixe ses comptes.
pub(super) const ZERNIO: &str = "zernio";
/// Les pages lues au plus, de 100 lignes chacune.
const PAGES: usize = 5;
/// Les comptes d'une requête de chiffres, au plus.
const ACCOUNTS_MAX: usize = 25;

/// L'identifiant Diffusion du compte Zernio `id`.
pub(super) fn ours(id: &str) -> String {
    format!("{ZERNIO}:{id}")
}

/// L'identifiant Zernio d'un compte de Diffusion.
pub(super) fn theirs(account: &str) -> &str {
    account
        .strip_prefix(ZERNIO)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(account)
}

/// Le compte de Diffusion qu'est `linked`.
fn account(linked: &Linked) -> Account {
    let name = linked
        .display_name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| linked.username.clone());
    Account {
        id: ours(&linked.id),
        name,
        network: linked.platform.clone(),
        disconnected: linked.status == "disconnected" || linked.needs_reconnection,
        handle: linked.username.clone(),
        avatar: linked.profile_picture.clone().unwrap_or_default(),
        ..Account::default()
    }
}

/// Les lignes de `path`, page après page, `query` en plus du curseur.
async fn paged<T: serde::de::DeserializeOwned>(
    api: &Api,
    key: &SecretString,
    path: &str,
    query: Vec<(&'static str, String)>,
) -> Result<Vec<T>, Fault> {
    let mut rows = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES {
        let mut ask = Ask::get(path);
        ask.query.clone_from(&query);
        ask.query.extend(cursor.take().map(|next| ("cursor", next)));
        let page: Page<T> = api.call(key, ask).await?;
        rows.extend(page.data);
        cursor = page.pagination.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    Ok(rows)
}

/// Les comptes où l'on publie : ceux que Zernio crée en passant (le
/// compte derrière une régie) n'en sont pas.
pub(super) async fn accounts(api: &Api, key: &SecretString) -> Result<Vec<Account>, Fault> {
    let query = vec![
        ("limit", "100".to_owned()),
        ("excludeHidden", "true".to_owned()),
    ];
    let linked: Vec<Linked> = paged(api, key, "/accounts", query).await?;
    Ok(linked
        .iter()
        .filter(|linked| linked.is_enabled)
        .map(account)
        .collect())
}

/// Les derniers posts, une ligne par destination sur un compte connu.
pub(super) async fn queue(
    api: &Api,
    key: &SecretString,
    known: &[Account],
) -> Result<Vec<Queued>, Fault> {
    let mut ask = Ask::get("/posts");
    ask.query.push(("limit", "50".to_owned()));
    let page: Page<Sent> = api.call(key, ask).await?;
    let mut queue = Vec::new();
    for sent in page.data.iter().filter(|sent| sent.status != "draft") {
        for leg in &sent.platforms {
            let channel = ours(&leg.account_id);
            if known.iter().any(|account| account.id == channel) {
                queue.push(queued(sent, leg, channel));
            }
        }
    }
    Ok(queue)
}

/// Une destination de `sent`, dans la file.
fn queued(sent: &Sent, leg: &Leg, channel: String) -> Queued {
    let status = match (leg.status.as_str(), sent.status.as_str()) {
        ("published", _) => "sent",
        ("failed" | "cancelled", _) => "error",
        ("processing" | "uploading", _) => "sending",
        (_, "pending_approval") => "needs_approval",
        _ => "scheduled",
    };
    let at = leg.published_at.as_ref().or(sent.scheduled_for.as_ref());
    Queued {
        id: sent.id.clone(),
        channel,
        status: status.to_owned(),
        text: sent.content.clone().unwrap_or_default(),
        link: leg.platform_post_url.clone().unwrap_or_default(),
        reason: leg
            .error
            .as_ref()
            .map(|said| said.message.clone())
            .unwrap_or_default(),
        at: at.and_then(|at| parse(at)),
        key: 0,
        connector: String::new(),
    }
}

/// Les publications de `known` depuis `since`, avec leurs chiffres.
pub(super) async fn posts(
    api: &Api,
    key: &SecretString,
    known: &[Account],
    since: i64,
) -> Result<Vec<Post>, Fault> {
    let mut posts = Vec::new();
    let day: String = rfc3339(since).chars().take(10).collect();
    for chunk in known.chunks(ACCOUNTS_MAX) {
        let ids: Vec<&str> = chunk.iter().map(|account| theirs(&account.id)).collect();
        let query = vec![
            ("accountId", ids.join(",")),
            ("fromDate", day.clone()),
            ("include", "post".to_owned()),
            ("limit", "100".to_owned()),
        ];
        let rows: Vec<Row> = paged(api, key, "/metrics/posts", query).await?;
        posts.extend(rows.iter().filter_map(|row| post(row, since)));
    }
    posts.sort_by_key(|post| std::cmp::Reverse(post.at));
    Ok(posts)
}

/// Une publication et ses chiffres, si elle date d'après `since`.
fn post(row: &Row, since: i64) -> Option<Post> {
    let at = parse(row.published_at.as_deref()?)?;
    if at < since {
        return None;
    }
    let counts: Vec<(String, f64)> = row
        .metrics
        .iter()
        .filter_map(|(name, value)| value.map(|value| (name.clone(), value)))
        .collect();
    let content = row.post.as_ref();
    Some(Post {
        account: ours(&row.account_id),
        at,
        harvest: Harvest::of_post(&counts),
        sheet: Sheet {
            id: row
                .post_id
                .clone()
                .or_else(|| row.external_post_id.clone())
                .unwrap_or_default(),
            text: content
                .and_then(|post| post.content.clone())
                .unwrap_or_default(),
            link: row.platform_post_url.clone().unwrap_or_default(),
            media: content.map_or(Media::Unknown, media),
        },
    })
}

/// La nature d'une publication, d'après ce que Zernio en dit.
fn media(content: &Content) -> Media {
    match content.media_type.as_deref() {
        Some("video") => Media::Video,
        Some("image" | "carousel") => Media::Image,
        Some("text") => Media::Text,
        _ => Media::Unknown,
    }
}
