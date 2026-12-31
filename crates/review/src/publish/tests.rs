//! Les épreuves de la publication, sans réseau : un faux site rend des
//! liens tirés du nom du fichier, et le faux Buffer des chiffres note
//! chaque post créé. Elles servent aussi aux épreuves de l'onglet.

mod request;
mod send;
mod site;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use super::site::SiteConfig;
use super::upload::{Links, UploadError, Uploader, Uploading};
use crate::buffer::BufferError;
use crate::buffer::tests::query_of;

/// La clé de PC des épreuves.
pub(crate) const PC_KEY: &str =
    "svm_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// Le faux site : il rend `https://site.test/<nom>?f=<format>`, sauf pour
/// un fichier nommé `refuse.*`.
#[derive(Default)]
pub(crate) struct FakeSite;

impl Uploader for FakeSite {
    fn upload<'a>(&'a self, site: &'a SiteConfig, path: &'a Path) -> Uploading<'a> {
        Box::pin(async move {
            site.key().ok_or(UploadError::Unset)?;
            let name = path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if name.starts_with("refuse") {
                return Err(UploadError::TooLarge);
            }
            let link = |format: &str| format!("https://site.test/{name}?f={format}");
            Ok(Links {
                raw: link("brut"),
                feed: link("fil"),
                jpeg: link("jpeg"),
            })
        })
    }
}

/// Un site réglé, la clé du PC posée.
pub(crate) fn site() -> SiteConfig {
    let mut site = SiteConfig::default();
    // La clé des épreuves est bien formée.
    let _set = site.set("", PC_KEY);
    site
}

/// Ce qu'un faux Buffer a reçu : chaque post créé (clé, corps), chaque
/// post supprimé.
#[derive(Clone, Default)]
pub(crate) struct Noted {
    pub created: Arc<Mutex<Vec<(String, Value)>>>,
    pub deleted: Arc<Mutex<Vec<String>>>,
}

impl Noted {
    pub(crate) fn created(&self) -> Vec<(String, Value)> {
        self.created
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn deleted(&self) -> Vec<String> {
        self.deleted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Un Buffer d'une organisation par clé : les comptes `accounts`
/// (identifiant, réseau) pour toutes, un post programmé `p-<clé>`, et la
/// création refusée sur un compte nommé `refuse`.
pub(crate) fn buffer(
    accounts: &'static [(&'static str, &'static str)],
    noted: &Noted,
) -> impl Fn(&str, &Value) -> Result<Value, BufferError> + Send + Sync + 'static {
    let noted = noted.clone();
    move |key, body| {
        if let Some(done) = mutation(&noted, key, body) {
            return Ok(done);
        }
        Ok(match query_of(body) {
            "channels" => {
                let channels: Vec<Value> = accounts
                    .iter()
                    .map(|(id, network)| json!({ "id": format!("{id}-{key}"), "name": id, "service": network }))
                    .collect();
                json!({ "channels": channels })
            }
            "posts" => json!({ "posts": { "edges": [{ "node": {
                "id": format!("p-{key}"), "status": "scheduled", "dueAt": "2030-01-01T10:00:00Z",
                "text": "à venir", "channelId": format!("{}-{key}", accounts[0].0) } }] } }),
            _ => {
                json!({ "account": { "email": format!("{key}@buffer.test"), "organizations": [{ "id": "org" }] } })
            }
        })
    }
}

/// La réponse à une création ou une suppression, notée ; rien pour une
/// lecture.
fn mutation(noted: &Noted, key: &str, body: &Value) -> Option<Value> {
    let query = body["query"].as_str().unwrap_or_default();
    if query.contains("createPost") {
        let input = body["variables"]["input"].clone();
        if input["channelId"] == "refuse" {
            return Some(json!({ "createPost": { "message": "photo refusée" } }));
        }
        let mut created = noted.created.lock().unwrap_or_else(PoisonError::into_inner);
        created.push((key.to_owned(), input));
        return Some(json!({ "createPost": { "post": { "id": "nouveau" } } }));
    }
    if query.contains("deletePost") {
        let id = body["variables"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let mut deleted = noted.deleted.lock().unwrap_or_else(PoisonError::into_inner);
        deleted.push(id.clone());
        return Some(json!({ "deletePost": { "id": id } }));
    }
    None
}
