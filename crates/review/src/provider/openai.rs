//! `OpenAI` (GPT) : du texte et une voix.
//!
//! D'après la référence de l'API (developers.openai.com, « Models › List »,
//! « Responses › Create », « Audio › Speech › Create », « Error codes »,
//! lues le 25/12/2026) : la clé part dans `Authorization: Bearer` ; `GET
//! /v1/models` liste les modèles sans rien coûter ; `POST /v1/responses`
//! écrit, le texte rendu étant dans les parties `output_text` des
//! messages de `output` ; `POST /v1/audio/speech` rend le fichier son
//! lui-même. Un refus est un JSON `{"error": {"message", "type", "code"}}` ;
//! un 429 de crédit épuisé porte le code `insufficient_quota`.
//!
//! Une sortie stricte (SV-473) part dans `text.format`, de type
//! `json_schema` et `strict` (« Structured Outputs »).
//!
//! **Les modèles par défaut sont ceux que la documentation conseille** à
//! qui ne sait pas lequel prendre : `gpt-6.3-astra` pour le texte. Pour la
//! voix, `gpt-4o-mini-tts`, que la page annonce retiré le 6 janvier 2027
//! au profit de l'API Realtime : à revoir avec SV-472.

use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::error::ProviderError;
use super::http::{Said, Web, parsed};
use super::kind::{Capability, Media, SoundAsk, TextAsk};
use super::port::{Probe, Provider, Reply};

const TEXT_MODEL: &str = "gpt-6.3-astra";
const SPEECH_MODEL: &str = "gpt-4o-mini-tts";
/// La voix par défaut, l'une des voix intégrées que la page liste.
const VOICE: &str = "alloy";
/// Les codes d'un crédit épuisé.
const QUOTA: &[&str] = &[
    "insufficient_quota",
    "credit_balance_exhausted",
    "organization_usage_limit_exceeded",
];

/// L'adaptateur d'`OpenAI`.
#[derive(Debug)]
pub(crate) struct OpenAi {
    web: Web,
    key: SecretString,
}

impl OpenAi {
    pub(crate) fn new(base: &str, key: SecretString) -> Self {
        Self {
            web: Web::new(base, said, QUOTA),
            key,
        }
    }

    /// Porte `body` en JSON à `path` ; le corps rendu et son type.
    async fn post(&self, path: &str, body: &Value) -> Result<(Vec<u8>, String), ProviderError> {
        let key = self.key.expose_secret();
        self.web
            .send(path, key, |client, url| {
                client
                    .post(url)
                    .bearer_auth(key)
                    .header(CONTENT_TYPE, "application/json")
                    .body(body.to_string())
            })
            .await
    }

    async fn write(&self, ask: &TextAsk) -> Result<String, ProviderError> {
        let mut body = json!({
            "model": ask.model.as_deref().unwrap_or(TEXT_MODEL),
            "input": ask.prompt,
        });
        if !ask.system.is_empty() {
            body["instructions"] = Value::String(ask.system.clone());
        }
        if let Some(schema) = &ask.schema {
            body["text"] = json!({ "format": {
                "type": "json_schema", "name": "svarog", "strict": true, "schema": schema,
            } });
        }
        let (reply, _) = self.post("/v1/responses", &body).await?;
        Ok(written(&parsed(&reply)?))
    }

    async fn speak(&self, ask: &SoundAsk) -> Result<Media, ProviderError> {
        if ask.kind != Capability::Voice {
            return Err(ProviderError::Unsupported);
        }
        if ask.reference.is_some() {
            return Err(ProviderError::NoExample);
        }
        let body = json!({
            "model": SPEECH_MODEL,
            "input": ask.prompt,
            "voice": ask.voice.as_deref().unwrap_or(VOICE),
            "response_format": "mp3",
        });
        let (bytes, _) = self.post("/v1/audio/speech", &body).await?;
        Ok(Media {
            bytes,
            mime: "audio/mpeg".into(),
        })
    }
}

impl Provider for OpenAi {
    fn probe(&self) -> Reply<'_, Probe> {
        Box::pin(async move {
            let key = self.key.expose_secret();
            let (body, _) = self
                .web
                .send("/v1/models", key, |client, url| {
                    client.get(url).bearer_auth(key)
                })
                .await?;
            let count = parsed(&body)?["data"]
                .as_array()
                .map(Vec::len)
                .ok_or_else(|| ProviderError::Unreadable("aucune liste de modèles".into()))?;
            Ok(Probe {
                said: format!("{count} modèles ouverts à cette clé"),
                tools: Vec::new(),
            })
        })
    }

    fn text<'a>(&'a self, ask: &'a TextAsk) -> Reply<'a, String> {
        Box::pin(self.write(ask))
    }

    fn sound<'a>(&'a self, ask: &'a SoundAsk) -> Reply<'a, Media> {
        Box::pin(self.speak(ask))
    }
}

/// Le texte des parties `output_text` des messages de `output`.
fn written(reply: &Value) -> String {
    let items = reply["output"].as_array().map_or(&[][..], Vec::as_slice);
    items
        .iter()
        .filter(|item| item["type"] == "message")
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .filter(|part| part["type"] == "output_text")
        .filter_map(|part| part["text"].as_str())
        .collect()
}

/// Le refus, tel qu'`OpenAI` l'écrit.
fn said(body: &[u8]) -> Said {
    let value: Value = serde_json::from_slice(body).unwrap_or_default();
    Said {
        code: value["error"]["code"].as_str().map(str::to_owned),
        message: value["error"]["message"].as_str().map(str::to_owned),
    }
}
