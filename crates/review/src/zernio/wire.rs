//! Ce que l'API v2 de Zernio rend (spécification `OpenAPI`
//! <https://zernio.com/openapi-v2.json>, lue le 26/12/2026) : un compte
//! relié, un post et ses destinations, une ligne de chiffres. Réduit aux
//! champs dont le connecteur se sert ; un champ que Zernio met à `null`
//! se lit vide.

use std::collections::BTreeMap;

use serde::Deserialize;

/// Une page : ses lignes, et le curseur de la suivante.
#[derive(Debug, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub(super) struct Page<T> {
    pub data: Vec<T>,
    #[serde(default)]
    pub pagination: Pagination,
}

/// `pagination` : `nextCursor` est nul sur la dernière page.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Pagination {
    pub next_cursor: Option<String>,
}

/// `Account`, un compte relié (`GET /accounts`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Linked {
    pub id: String,
    pub platform: String,
    pub username: String,
    pub display_name: Option<String>,
    pub profile_picture: Option<String>,
    /// `connected`, `disconnected` ou `parked`.
    pub status: String,
    pub needs_reconnection: bool,
    pub is_enabled: bool,
    /// Nul quand Zernio ne l'a pas encore relevé.
    pub followers_count: Option<f64>,
}

/// Un post et ses destinations (`GET /posts`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Sent {
    pub id: String,
    /// `draft`, `scheduled`, `publishing`, `published`, `failed`,
    /// `partial`, `pending_approval`, `cancelled`.
    pub status: String,
    pub content: Option<String>,
    pub scheduled_for: Option<String>,
    pub platforms: Vec<Leg>,
}

/// Une destination d'un post.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Leg {
    pub account_id: String,
    /// `pending`, `processing`, `uploading`, `published`, `failed`,
    /// `cancelled`.
    pub status: String,
    pub published_at: Option<String>,
    pub platform_post_url: Option<String>,
    pub error: Option<Said>,
}

/// L'erreur d'une destination.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Said {
    pub message: String,
}

/// Une ligne de `GET /metrics/posts` : une publication et ses chiffres.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Row {
    pub post_id: Option<String>,
    pub external_post_id: Option<String>,
    pub account_id: String,
    pub platform_post_url: Option<String>,
    pub published_at: Option<String>,
    /// Nul quand le réseau ne rend pas le compteur.
    pub metrics: BTreeMap<String, Option<f64>>,
    /// Avec `include=post`.
    pub post: Option<Content>,
}

/// Le contenu d'une publication, avec `include=post`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Content {
    pub content: Option<String>,
    pub media_type: Option<String>,
}
