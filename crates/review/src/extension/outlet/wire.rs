//! Ce que les outils `connector_*` d'une extension rendent (SV-498), lu
//! avant d'entrer dans Diffusion. Les champs que Diffusion pose elle-même
//! (`connector`, `key`, `pack`) n'y sont pas : l'extension n'a pas à les
//! connaître. Tout champ facultatif prend son défaut, pour qu'une
//! extension n'écrive que ce que son service sait.
//!
//! La référence est `docs/extensions/connecteur.md`.

use serde::Deserialize;
use serde_json::Value;

use crate::buffer::{Account, Harvest, Media, Post, Sheet};
use crate::connector::{Audience, Fault};
use crate::publish::Queued;

/// Un compte, tel que `connector_roster` le rend.
#[derive(Deserialize)]
pub(super) struct WireAccount {
    id: String,
    name: String,
    network: String,
    #[serde(default)]
    disconnected: bool,
    #[serde(default)]
    handle: String,
    #[serde(default)]
    avatar: String,
}

impl From<WireAccount> for Account {
    fn from(wire: WireAccount) -> Self {
        Self {
            id: wire.id,
            name: wire.name,
            network: wire.network,
            disconnected: wire.disconnected,
            handle: wire.handle,
            avatar: wire.avatar,
            ..Self::default()
        }
    }
}

/// La réponse de `connector_roster`.
#[derive(Deserialize)]
pub(super) struct WireRoster {
    #[serde(default)]
    pub owner: Option<String>,
    pub accounts: Vec<WireAccount>,
    #[serde(default)]
    pub scopes: Vec<String>,
}

/// Les compteurs d'un post.
#[derive(Default, Deserialize)]
#[serde(default)]
struct WireFigures {
    views: f64,
    reactions: f64,
    comments: f64,
    shares: f64,
    saves: f64,
}

/// Un post publié, tel que `connector_harvest` le rend.
#[derive(Deserialize)]
pub(super) struct WirePost {
    account: String,
    at: i64,
    #[serde(default)]
    figures: WireFigures,
    #[serde(default)]
    id: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    media: Media,
}

impl From<WirePost> for Post {
    fn from(wire: WirePost) -> Self {
        let figures = wire.figures;
        Self {
            account: wire.account,
            at: wire.at,
            harvest: Harvest {
                posts: 1,
                views: figures.views,
                reactions: figures.reactions,
                comments: figures.comments,
                shares: figures.shares,
                saves: figures.saves,
            },
            sheet: Sheet {
                id: wire.id,
                text: wire.text,
                link: wire.link,
                media: wire.media,
            },
        }
    }
}

/// La réponse de `connector_harvest`.
#[derive(Deserialize)]
pub(super) struct WirePosts {
    pub posts: Vec<WirePost>,
}

/// Un post suivi, tel que `connector_queue` le rend.
#[derive(Deserialize)]
pub(super) struct WireQueued {
    id: String,
    channel: String,
    status: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    link: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    at: Option<i64>,
}

impl From<WireQueued> for Queued {
    fn from(wire: WireQueued) -> Self {
        Self {
            id: wire.id,
            channel: wire.channel,
            status: wire.status,
            text: wire.text,
            link: wire.link,
            reason: wire.reason,
            at: wire.at,
            key: 0,
            connector: String::new(),
        }
    }
}

/// La réponse de `connector_queue`.
#[derive(Deserialize)]
pub(super) struct WireQueue {
    pub queue: Vec<WireQueued>,
}

/// La réponse de `connector_publish`.
#[derive(Deserialize)]
pub(super) struct WirePublished {
    #[serde(default)]
    pub id: String,
}

/// La réponse de `connector_audience`.
#[derive(Deserialize)]
pub(super) struct WireAudience {
    followers: f64,
}

impl From<WireAudience> for Audience {
    fn from(wire: WireAudience) -> Self {
        Self {
            followers: wire.followers,
        }
    }
}

/// Le `Fault` d'une réponse `isError` : son champ `fault`, s'il en porte
/// un connu, ou un refus qui dit son texte.
pub(super) fn fault(structured: Option<&Value>, text: String) -> Fault {
    let named = structured
        .and_then(|value| value.get("fault"))
        .and_then(Value::as_str);
    match named {
        Some("key_refused") => Fault::KeyRefused,
        Some("throttled") => Fault::Throttled,
        Some("unreachable") => Fault::Unreachable(text),
        Some("down") => Fault::Down(503),
        _ => Fault::Refused(text),
    }
}
