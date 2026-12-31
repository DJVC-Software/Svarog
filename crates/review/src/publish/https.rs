//! L'adaptateur https du site Svarog (SV-372) : `POST
//! {adresse}/api/montage/exports`, la clé du PC en `Authorization:
//! Bearer`, le fichier en `multipart/form-data` sous le champ `fichier`.
//! La réponse 201 porte ses liens signés.
//!
//! Le corps est assemblé à la main plutôt que par la feature `multipart`
//! de reqwest, qui tirerait `mime_guess` dans l'arbre pour un seul champ.
//! Le fichier est lu en entier, hors du runtime (`spawn_blocking`) : un
//! export tient en mémoire, et le site plafonne sa taille.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, StatusCode};
use serde::Deserialize;

use super::site::SiteConfig;
use super::upload::{Links, UploadError, Uploader, Uploading};
use crate::buffer::https::client;

/// Ce qu'un dépôt attend sa réponse : un gros export sur une connexion
/// lente.
const TIMEOUT: Duration = Duration::from_mins(30);
/// La plus longue réponse lue : trois liens et un nom.
const MAX_REPLY: usize = 64 << 10;

/// Le client https du site Svarog.
#[derive(Debug)]
pub struct SiteHttps {
    /// Le client, ou ce qui l'a empêché de se construire.
    client: Result<Client, String>,
}

impl SiteHttps {
    /// Le client, sa pile TLS assemblée.
    #[must_use]
    pub fn new() -> Self {
        Self {
            client: client(TIMEOUT),
        }
    }
}

impl Default for SiteHttps {
    fn default() -> Self {
        Self::new()
    }
}

impl Uploader for SiteHttps {
    fn upload<'a>(&'a self, site: &'a SiteConfig, path: &'a Path) -> Uploading<'a> {
        Box::pin(async move {
            let client = self
                .client
                .as_ref()
                .map_err(|reason| UploadError::Unreachable(reason.clone()))?;
            let key = site.key().ok_or(UploadError::Unset)?;
            let (boundary, body) = form(path).await?;
            let response = client
                .post(format!("{}/api/montage/exports", site.address()))
                .bearer_auth(key.expose_secret())
                .header(
                    reqwest::header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .body(body)
                .send()
                .await
                .map_err(|error| UploadError::Unreachable(error.without_url().to_string()))?;
            let status = response.status();
            let bytes = response
                .bytes()
                .await
                .map_err(|error| UploadError::Unreachable(error.without_url().to_string()))?;
            reply(status, &bytes)
        })
    }
}

/// La frontière et le corps du formulaire qui porte `path`.
async fn form(path: &Path) -> Result<(String, Vec<u8>), UploadError> {
    let unreadable = |detail: String| UploadError::File {
        path: path.display().to_string(),
        detail,
    };
    let owned = path.to_path_buf();
    let content = tokio::task::spawn_blocking(move || std::fs::read(owned))
        .await
        .map_err(|error| unreadable(error.to_string()))?
        .map_err(|error| unreadable(error.to_string()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let boundary = format!("svarog-{:x}{:x}", stamp.as_secs(), stamp.subsec_nanos());
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    Ok((boundary.clone(), body(&boundary, &name, &content)))
}

/// Le corps `multipart/form-data` d'un seul champ `fichier`. Un guillemet
/// ou un saut de ligne dans le nom fermerait l'en-tête : il devient `_`.
pub(super) fn body(boundary: &str, name: &str, content: &[u8]) -> Vec<u8> {
    let name: String = name
        .chars()
        .map(|c| {
            if c == '"' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"fichier\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    );
    let mut body = Vec::with_capacity(head.len() + content.len() + boundary.len() + 8);
    body.extend_from_slice(head.as_bytes());
    body.extend_from_slice(content);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[derive(Deserialize)]
struct Deposited {
    liens: Signed,
}

#[derive(Deserialize)]
struct Signed {
    brut: String,
    fil: String,
    jpeg: String,
}

#[derive(Deserialize, Default)]
struct Told {
    #[serde(default)]
    erreur: String,
}

/// Ce que la réponse `status`, de corps `bytes`, dit du dépôt.
pub(super) fn reply(status: StatusCode, bytes: &[u8]) -> Result<Links, UploadError> {
    if bytes.len() > MAX_REPLY {
        return Err(UploadError::Unreadable("réponse trop longue".into()));
    }
    match status.as_u16() {
        201 | 200 => {
            let deposited: Deposited = serde_json::from_slice(bytes)
                .map_err(|error| UploadError::Unreadable(error.to_string()))?;
            let Signed { brut, fil, jpeg } = deposited.liens;
            Ok(Links {
                raw: brut,
                feed: fil,
                jpeg,
            })
        }
        401 => Err(UploadError::KeyRefused),
        413 => Err(UploadError::TooLarge),
        415 => Err(UploadError::NotMedia),
        code => {
            let told: Told = serde_json::from_slice(bytes).unwrap_or_default();
            let said = if told.erreur.is_empty() {
                format!("HTTP {code}")
            } else {
                told.erreur
            };
            Err(UploadError::Refused(said))
        }
    }
}
