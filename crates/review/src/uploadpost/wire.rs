//! Ce que l'API d'Upload-Post rend (documentation lue le 26/12/2026) : les
//! profils et leurs comptes, les envois programmés, l'historique, et les
//! chiffres. Réduit aux champs dont le connecteur se sert.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

/// `GET /api/uploadposts/users`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Profiles {
    pub profiles: Vec<Profile>,
}

/// Un profil : son identifiant (`user` à l'envoi) et ses comptes par
/// réseau, un objet quand le compte est relié, `""` ou nul sinon.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Profile {
    pub username: String,
    pub social_accounts: BTreeMap<String, Value>,
}

/// `GET /api/uploadposts/schedule`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Schedule {
    pub scheduled_posts: Vec<Job>,
}

/// Un envoi programmé.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Job {
    #[serde(rename = "job_id")]
    pub id: String,
    pub scheduled_date: String,
    pub profile_username: String,
    pub title: String,
    pub platforms: Vec<String>,
}

/// `GET /api/uploadposts/history`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct History {
    pub history: Vec<Row>,
    pub in_progress: Vec<Row>,
}

/// Une ligne de l'historique : un réseau d'un envoi.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Row {
    pub profile_username: String,
    pub platform: String,
    /// `video`, `photo` ou `text`.
    pub media_type: String,
    pub upload_timestamp: String,
    pub success: bool,
    pub post_url: Option<String>,
    pub error_message: Option<String>,
    pub post_title: Option<String>,
    pub job_id: Option<String>,
    pub request_id: Option<String>,
}
