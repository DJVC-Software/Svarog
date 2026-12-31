//! Anthropic (Claude) : du texte.
//!
//! D'après la documentation de l'API (platform.claude.com, pages
//! « Developer API keys », « List Models », « API versions » et « Claude
//! API errors », lues le 25/12/2026) : la clé part dans `Authorization:
//! Bearer`, la version dans `anthropic-version: 2026-10-21` ; `GET
//! /v1/models` liste les modèles, du plus récent au plus ancien, sans rien
//! coûter ; `POST /v1/messages` écrit. Un refus est un JSON `{"type":
//! "error", "error": {"type", "message"}}`.
//!
//! **Une sortie stricte** (SV-473) part dans `output_config.format`, de
//! type `json_schema` (page « Using a raw JSON schema for structured
//! outputs », lue le 25/12/2026) : la réponse est alors le JSON seul,
//! dans le bloc `text`.
//!
//! **Le modèle par défaut est le premier que la liste rend** : le plus
//! récent, plutôt qu'un identifiant écrit ici qui vieillirait. La
//! température n'est pas envoyée : la version 2026-10-21 la refuse.

use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::error::ProviderError;
use super::http::{Said, Web, parsed};
use super::kind::TextAsk;
use super::port::{Probe, Provider, Reply};

/// La version de l'API que Svarog parle.
const VERSION: &str = "2026-10-21";
/// Ce qu'une réponse écrit au plus.
const MAX_TOKENS: u32 = 4096;

/// L'adaptateur d'Anthropic.
#[derive(Debug)]
pub(crate) struct Anthropic {
    web: Web,
    key: SecretString,
}

impl Anthropic {
    pub(crate) fn new(base: &str, key: SecretString) -> Self {
        Self {
            web: Web::new(base, said, &[]),
            key,
        }
    }

    /// Les modèles, du plus récent au plus ancien.
    async fn models(&self) -> Result<Vec<String>, ProviderError> {
        let key = self.key.expose_secret();
        let (body, _) = self
            .web
            .send("/v1/models?limit=100", key, |client, url| {
                client
                    .get(url)
                    .bearer_auth(key)
                    .header("anthropic-version", VERSION)
            })
            .await?;
        let listed = parsed(&body)?;
        let ids = listed["data"].as_array().map(|models| {
            models
                .iter()
                .filter_map(|model| model["id"].as_str().map(str::to_owned))
                .collect()
        });
        ids.ok_or_else(|| ProviderError::Unreadable("aucune liste de modèles".into()))
    }

    async fn write(&self, ask: &TextAsk) -> Result<String, ProviderError> {
        let model = match &ask.model {
            Some(model) => model.clone(),
            None => self.models().await?.into_iter().next().ok_or_else(|| {
                ProviderError::Incomplete("aucun modèle ouvert à cette clé".into())
            })?,
        };
        let mut body = json!({
            "model": model,
            "max_tokens": MAX_TOKENS,
            "messages": [{ "role": "user", "content": ask.prompt }],
        });
        if !ask.system.is_empty() {
            body["system"] = Value::String(ask.system.clone());
        }
        if let Some(schema) = &ask.schema {
            body["output_config"] =
                json!({ "format": { "type": "json_schema", "schema": schema } });
        }
        let key = self.key.expose_secret();
        let (reply, _) = self
            .web
            .send("/v1/messages", key, |client, url| {
                client
                    .post(url)
                    .bearer_auth(key)
                    .header("anthropic-version", VERSION)
                    .header(CONTENT_TYPE, "application/json")
                    .body(body.to_string())
            })
            .await?;
        written(&parsed(&reply)?)
    }
}

impl Provider for Anthropic {
    fn probe(&self) -> Reply<'_, Probe> {
        Box::pin(async move {
            let models = self.models().await?;
            let said = match models.first() {
                Some(newest) => format!("{} modèles, le plus récent {newest}", models.len()),
                None => "aucun modèle ouvert à cette clé".to_owned(),
            };
            Ok(Probe {
                said,
                tools: Vec::new(),
            })
        })
    }

    fn text<'a>(&'a self, ask: &'a TextAsk) -> Reply<'a, String> {
        Box::pin(self.write(ask))
    }
}

/// Les blocs `text` de la réponse, l'un après l'autre.
fn written(reply: &Value) -> Result<String, ProviderError> {
    let blocks = reply["content"]
        .as_array()
        .ok_or_else(|| ProviderError::Unreadable("aucun contenu".into()))?;
    Ok(blocks
        .iter()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect())
}

/// Le refus, tel qu'Anthropic l'écrit.
fn said(body: &[u8]) -> Said {
    let value: Value = serde_json::from_slice(body).unwrap_or_default();
    Said {
        code: value["error"]["type"].as_str().map(str::to_owned),
        message: value["error"]["message"].as_str().map(str::to_owned),
    }
}
