//! Ce que Diffusion lit d'un compte Mastodon : ses posts publiés et leurs
//! chiffres (favoris, partages, réponses ; Mastodon ne compte pas les
//! vues), et sa file : les posts programmés, puis les derniers partis.

use super::api::{Api, Ask};
use super::key::Login;
use super::wire::{Scheduled, Status, text_of};
use crate::buffer::paris::parse;
use crate::buffer::{Harvest, Media, Post, Sheet};
use crate::connector::Fault;
use crate::publish::Queued;

/// Les pages de posts lues au plus, de 40 chacune.
const PAGES: usize = 5;
/// Les posts de la file : la première page.
const RECENT: usize = 20;

/// Les posts du compte `id` (chez l'instance) publiés depuis `since`,
/// rangés sous `account` (chez Diffusion), du plus récent au plus ancien.
pub(super) async fn posts(
    api: &Api,
    login: &Login,
    (id, account): (&str, &str),
    since: i64,
) -> Result<Vec<Post>, Fault> {
    let mut posts = Vec::new();
    let mut before = String::new();
    for _ in 0..PAGES {
        let path = format!("/api/v1/accounts/{id}/statuses?limit=40&exclude_reblogs=true{before}");
        let (_, page): (u16, Vec<Status>) = api.call(login, Ask::get(&path)).await?;
        let Some(last) = page.last() else {
            break;
        };
        before = format!("&max_id={}", last.id);
        for status in &page {
            let at = parse(&status.created_at).unwrap_or_default();
            if at < since {
                return Ok(posts);
            }
            posts.push(post(status, account, at));
        }
    }
    Ok(posts)
}

/// Un post et ses chiffres.
fn post(status: &Status, account: &str, at: i64) -> Post {
    let counts = [
        ("likes".to_owned(), status.favourites_count),
        ("reposts".to_owned(), status.reblogs_count),
        ("comments".to_owned(), status.replies_count),
    ];
    Post {
        account: account.to_owned(),
        at,
        harvest: Harvest::of_post(&counts),
        sheet: Sheet {
            id: status.id.clone(),
            text: text_of(&status.content),
            link: status.url.clone().unwrap_or_default(),
            media: media(status),
        },
    }
}

/// La nature d'un post, d'après ses médias.
fn media(status: &Status) -> Media {
    let kinds = || {
        status
            .media_attachments
            .iter()
            .map(|media| media.kind.as_str())
    };
    if kinds().any(|kind| matches!(kind, "video" | "gifv")) {
        Media::Video
    } else if kinds().any(|kind| kind == "image") {
        Media::Image
    } else if status.media_attachments.is_empty() {
        Media::Text
    } else {
        Media::Unknown
    }
}

/// La file du compte `id`, rangée sous `account` : les programmés, puis
/// les derniers publiés.
pub(super) async fn queue(
    api: &Api,
    login: &Login,
    (id, account): (&str, &str),
) -> Result<Vec<Queued>, Fault> {
    let (_, scheduled): (u16, Vec<Scheduled>) = api
        .call(login, Ask::get("/api/v1/scheduled_statuses?limit=40"))
        .await?;
    let path = format!("/api/v1/accounts/{id}/statuses?limit={RECENT}&exclude_reblogs=true");
    let (_, sent): (u16, Vec<Status>) = api.call(login, Ask::get(&path)).await?;
    let queued = |id: &str, status: &str, text: String| Queued {
        id: id.to_owned(),
        channel: account.to_owned(),
        status: status.to_owned(),
        text,
        link: String::new(),
        reason: String::new(),
        at: None,
        key: 0,
        connector: String::new(),
    };
    let ahead = scheduled.iter().map(|post| Queued {
        at: parse(&post.at),
        ..queued(&post.id, "scheduled", post.params.text.clone())
    });
    let gone = sent.iter().map(|post| Queued {
        at: parse(&post.created_at),
        link: post.url.clone().unwrap_or_default(),
        ..queued(&post.id, "sent", text_of(&post.content))
    });
    Ok(ahead.chain(gone).collect())
}
