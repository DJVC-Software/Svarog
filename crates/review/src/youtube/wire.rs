//! Les ressources de l'API de données `YouTube` que le connecteur lit
//! (documentation lue le 25/12/2026,
//! <https://developers.google.com/youtube/v3/docs>) : `channel`,
//! `playlistItem` et `video`, réduites aux champs dont il se sert. Les
//! compteurs y sont des chaînes de chiffres.

use serde::Deserialize;

/// Une liste de ressources.
#[derive(Debug, Deserialize)]
#[serde(default)]
pub(super) struct List<T> {
    pub items: Vec<T>,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

/// `channel`, la chaîne du compte.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Channel {
    pub id: String,
    pub snippet: Snippet,
    pub statistics: Statistics,
    pub content_details: ChannelDetails,
}

/// Ce qui décrit une chaîne ou une vidéo.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Snippet {
    pub title: String,
    pub description: String,
    /// `@djvc`, pour une chaîne.
    pub custom_url: String,
    pub published_at: String,
    pub thumbnails: Thumbnails,
}

/// Les miniatures.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Thumbnails {
    pub default: Thumbnail,
}

/// Une miniature.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Thumbnail {
    pub url: String,
}

/// Les compteurs d'une chaîne ou d'une vidéo.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Statistics {
    #[serde(rename = "subscriberCount")]
    pub subscribers: String,
    #[serde(rename = "viewCount")]
    pub views: String,
    #[serde(rename = "likeCount")]
    pub likes: String,
    #[serde(rename = "commentCount")]
    pub comments: String,
}

/// Ce qu'une chaîne relie : la liste de ses vidéos envoyées.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct ChannelDetails {
    pub related_playlists: Playlists,
}

/// Les listes d'une chaîne.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Playlists {
    pub uploads: String,
}

/// `playlistItem`, une vidéo de la liste des envois.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Item {
    pub content_details: ItemDetails,
}

/// La vidéo d'un `playlistItem`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct ItemDetails {
    pub video_id: String,
}

/// `video`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Video {
    pub id: String,
    pub snippet: Snippet,
    pub status: Status,
    pub statistics: Statistics,
}

/// L'état d'une vidéo.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Status {
    /// `uploaded`, `processed`, `failed`, `rejected`, `deleted`.
    #[serde(rename = "uploadStatus")]
    pub upload: String,
    /// `public`, `unlisted`, `private`.
    #[serde(rename = "privacyStatus")]
    pub privacy: String,
    /// L'heure de mise en ligne d'une vidéo programmée.
    pub publish_at: String,
    pub failure_reason: String,
    pub rejection_reason: String,
}

/// Un compteur de `YouTube`, lu en nombre ; zéro s'il est absent.
pub(super) fn count(text: &str) -> f64 {
    text.parse().unwrap_or(0.0)
}
