//! Ce que Diffusion lit d'une chaîne `YouTube` : la chaîne elle-même
//! (`channels.list`, 1 unité de quota), ses dernières vidéos par la liste
//! de ses envois (`playlistItems.list` puis `videos.list`, 1 unité
//! chacun), leurs chiffres (vues, j'aime, commentaires) et leur état.

use svarog_platform::secret::SecretString;

use super::api::{Ask, Google, call, read};
use super::wire::{Channel, Item, List, Video, count};
use crate::buffer::paris::parse;
use crate::buffer::{Harvest, Media, Post, Sheet};
use crate::connector::Fault;
use crate::publish::Queued;
use crate::web::Web;

/// Les vidéos lues au plus : une page.
const RECENT: &str = "50";

/// La chaîne du jeton `access`.
pub(super) async fn channel(
    web: &Web,
    google: &Google,
    access: &SecretString,
) -> Result<Channel, Fault> {
    let url = format!("{}/channels", google.api);
    let query = [
        ("part", "snippet,statistics,contentDetails"),
        ("mine", "true"),
    ];
    let list: List<Channel> = read(&call(web, Some(access), Ask::get(&url, &query)?).await?)?;
    list.items
        .into_iter()
        .next()
        .ok_or_else(|| Fault::Refused("ce compte Google n'a pas de chaîne YouTube".into()))
}

/// Les dernières vidéos de la liste des envois `uploads`.
pub(super) async fn videos(
    web: &Web,
    google: &Google,
    access: &SecretString,
    uploads: &str,
) -> Result<Vec<Video>, Fault> {
    let url = format!("{}/playlistItems", google.api);
    let query = [
        ("part", "contentDetails"),
        ("playlistId", uploads),
        ("maxResults", RECENT),
    ];
    let items: List<Item> = read(&call(web, Some(access), Ask::get(&url, &query)?).await?)?;
    let ids: Vec<&str> = items
        .items
        .iter()
        .map(|item| item.content_details.video_id.as_str())
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!("{}/videos", google.api);
    let ids = ids.join(",");
    let query = [("part", "snippet,status,statistics"), ("id", ids.as_str())];
    let videos: List<Video> = read(&call(web, Some(access), Ask::get(&url, &query)?).await?)?;
    Ok(videos.items)
}

/// Le lien d'une vidéo.
fn link(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// Les vidéos publiques de `videos` publiées depuis `since`, rangées sous
/// `account`, avec leurs chiffres.
pub(super) fn posts(videos: &[Video], account: &str, since: i64) -> Vec<Post> {
    let public = videos
        .iter()
        .filter(|video| video.status.privacy == "public");
    public
        .filter_map(|video| {
            let at = parse(&video.snippet.published_at).filter(|at| *at >= since)?;
            let figures = &video.statistics;
            let counts = [
                ("views".to_owned(), count(&figures.views)),
                ("likes".to_owned(), count(&figures.likes)),
                ("comments".to_owned(), count(&figures.comments)),
            ];
            Some(Post {
                account: account.to_owned(),
                at,
                harvest: Harvest::of_post(&counts),
                sheet: Sheet {
                    id: video.id.clone(),
                    text: video.snippet.title.clone(),
                    link: link(&video.id),
                    media: Media::Video,
                },
            })
        })
        .collect()
}

/// La file de `videos`, rangée sous `account` : programmée tant qu'elle
/// attend son heure, en cours tant que `YouTube` la traite, en échec si
/// `YouTube` l'a refusée.
pub(super) fn queue(videos: &[Video], account: &str) -> Vec<Queued> {
    videos
        .iter()
        .map(|video| {
            let status = &video.status;
            let (said, reason) = match status.upload.as_str() {
                "failed" => ("error", status.failure_reason.clone()),
                "rejected" => ("error", status.rejection_reason.clone()),
                "uploaded" => ("sending", String::new()),
                _ if status.privacy == "private" && !status.publish_at.is_empty() => {
                    ("scheduled", String::new())
                }
                _ => ("sent", String::new()),
            };
            let at = parse(&status.publish_at).or_else(|| parse(&video.snippet.published_at));
            Queued {
                id: video.id.clone(),
                channel: account.to_owned(),
                status: said.to_owned(),
                text: video.snippet.title.clone(),
                link: link(&video.id),
                reason,
                at,
                key: 0,
                connector: String::new(),
            }
        })
        .collect()
}
