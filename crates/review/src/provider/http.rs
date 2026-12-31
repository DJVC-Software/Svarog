//! Le fil commun des fournisseurs distants : le client https de Buffer
//! (`buffer/https.rs`, `ring` et les racines du poste, sans redirection,
//! pour qu'une clé ne suive pas un renvoi vers un autre hôte), une
//! réponse bornée, et le statut traduit en [`ProviderError`].
//!
//! **L'adresse de base se règle** ([`Endpoints`]) : les épreuves la font
//! pointer vers un serveur local, en clair ; le poste garde les adresses
//! officielles.

use std::time::Duration;

use reqwest::{Client, RequestBuilder, Response};

use super::error::{ProviderError, scrub};

/// Ce qu'une génération attend sa réponse entière : une musique de
/// plusieurs minutes se compose longtemps.
const TIMEOUT: Duration = Duration::from_secs(300);
/// La plus longue réponse lue : un son ou une image.
const MAX_REPLY: usize = 50 * 1024 * 1024;

/// Les adresses de base des services.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// L'API d'Anthropic.
    pub anthropic: String,
    /// L'API d'`OpenAI`.
    pub openai: String,
    /// L'API d'`ElevenLabs`.
    pub elevenlabs: String,
}

impl Default for Endpoints {
    /// Les adresses que la documentation de chaque service donne.
    fn default() -> Self {
        Self {
            anthropic: "https://api.anthropic.com".into(),
            openai: "https://api.openai.com".into(),
            elevenlabs: "https://api.elevenlabs.io".into(),
        }
    }
}

/// Ce qu'un service dit d'un refus : son code à lui, et son message.
#[derive(Debug, Default)]
pub(super) struct Said {
    pub code: Option<String>,
    pub message: Option<String>,
}

/// Lit le refus dans le corps, à la façon du service.
pub(super) type Reader = fn(&[u8]) -> Said;

/// Un service distant : le client, son adresse de base, et la façon de
/// lire ses refus.
#[derive(Clone, Debug)]
pub(super) struct Web {
    client: Result<Client, String>,
    base: String,
    reader: Reader,
    /// Les codes que le service donne à un crédit épuisé.
    quota: &'static [&'static str],
}

impl Web {
    pub(super) fn new(base: &str, reader: Reader, quota: &'static [&'static str]) -> Self {
        Self {
            client: crate::buffer::https::client(TIMEOUT),
            base: base.trim_end_matches('/').to_owned(),
            reader,
            quota,
        }
    }

    /// Envoie la requête que `build` prépare sur l'adresse de `path` ;
    /// rend le corps et son type, ou le refus lu sans `key`.
    pub(super) async fn send(
        &self,
        path: &str,
        key: &str,
        build: impl FnOnce(&Client, String) -> RequestBuilder + Send,
    ) -> Result<(Vec<u8>, String), ProviderError> {
        let client = self
            .client
            .as_ref()
            .map_err(|reason| ProviderError::Unreachable(reason.clone()))?;
        let response = build(client, format!("{}{path}", self.base))
            .send()
            .await
            .map_err(|error| ProviderError::Unreachable(error.without_url().to_string()))?;
        let status = response.status().as_u16();
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let body = read(response).await?;
        if status >= 400 {
            return Err(self.refusal(status, &body, key));
        }
        Ok((body, mime))
    }

    /// Le refus de statut `status` et de corps `body`.
    fn refusal(&self, status: u16, body: &[u8], key: &str) -> ProviderError {
        let said = (self.reader)(body);
        if said
            .code
            .as_deref()
            .is_some_and(|code| self.quota.contains(&code))
        {
            return ProviderError::Quota;
        }
        match status {
            401 => ProviderError::KeyRefused,
            402 => ProviderError::Quota,
            429 => ProviderError::Throttled,
            500.. => ProviderError::Down(status),
            _ => ProviderError::Refused {
                status,
                said: scrub(&said.message.unwrap_or_default(), key),
            },
        }
    }
}

/// Le corps de `response`, lu morceau par morceau jusqu'à la borne.
async fn read(mut response: Response) -> Result<Vec<u8>, ProviderError> {
    let mut body = Vec::new();
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|error| ProviderError::Unreachable(error.without_url().to_string()))?;
        let Some(chunk) = chunk else {
            return Ok(body);
        };
        if body.len() + chunk.len() > MAX_REPLY {
            return Err(ProviderError::Unreadable("réponse trop longue".into()));
        }
        body.extend_from_slice(&chunk);
    }
}

/// Le JSON de `body`, ou ce qui l'empêche de se lire.
pub(super) fn parsed(body: &[u8]) -> Result<serde_json::Value, ProviderError> {
    serde_json::from_slice(body).map_err(|error| ProviderError::Unreadable(error.to_string()))
}
