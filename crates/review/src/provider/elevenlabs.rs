//! `ElevenLabs` : la voix, les bruitages, la musique.
//!
//! D'après la référence de l'API (elevenlabs.io/docs/api-reference, pages
//! « Get user », « Text to speech › Convert », « Text to sound effects ›
//! Convert » et « Music › Compose », lues le 25/12/2026) : la clé part dans
//! `xi-api-key`, comme pour l'adaptateur du serveur (`svarog-speech`) ;
//! `GET /v1/user` lit le compte et son abonnement ; `POST
//! /v1/text-to-speech/{voice_id}`, `POST /v1/sound-generation` (`text`,
//! `duration_seconds` de 0,5 à 30) et `POST /v1/music` (`prompt`,
//! `music_length_ms` de 3 000 à 600 000) rendent le fichier son lui-même,
//! en MP3 par défaut. Un refus est un JSON `{"detail": {"status",
//! "message"}}` ; un crédit épuisé y porte `quota_exceeded`, sous un 401.

use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::error::ProviderError;
use super::http::{Said, Web, parsed};
use super::kind::{Capability, Media, SoundAsk};
use super::port::{Probe, Provider, Reply};

/// Le modèle de voix que le service prend sans `model_id`, nommé pour
/// que le choix se voie : il couvre le français.
const VOICE_MODEL: &str = "eleven_multilingual_v2";
const QUOTA: &[&str] = &["quota_exceeded"];

/// L'adaptateur d'`ElevenLabs`.
#[derive(Debug)]
pub(crate) struct ElevenLabs {
    web: Web,
    key: SecretString,
}

impl ElevenLabs {
    pub(crate) fn new(base: &str, key: SecretString) -> Self {
        Self {
            web: Web::new(base, said, QUOTA),
            key,
        }
    }

    async fn make(&self, ask: &SoundAsk) -> Result<Media, ProviderError> {
        let (path, body) = request(ask)?;
        let key = self.key.expose_secret();
        let (bytes, _) = self
            .web
            .send(&path, key, |client, url| {
                client
                    .post(url)
                    .header("xi-api-key", key)
                    .header(CONTENT_TYPE, "application/json")
                    .body(body.to_string())
            })
            .await?;
        Ok(Media {
            bytes,
            mime: "audio/mpeg".into(),
        })
    }
}

/// Le chemin et le corps de la demande `ask`.
fn request(ask: &SoundAsk) -> Result<(String, Value), ProviderError> {
    // Ces trois appels ne prennent aucun son d'exemple : en joindre un
    // ailleurs (le clonage de voix) est un autre service, payant à part.
    if ask.reference.is_some() {
        return Err(ProviderError::NoExample);
    }
    match ask.kind {
        Capability::Voice => {
            let voice = ask
                .voice
                .as_deref()
                .ok_or_else(|| ProviderError::Incomplete("choisir une voix ElevenLabs".into()))?;
            // L'identifiant entre dans le chemin : rien d'autre qu'un mot.
            if voice.is_empty() || !voice.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(ProviderError::Incomplete(
                    "voix ElevenLabs mal écrite".into(),
                ));
            }
            let body = json!({ "text": ask.prompt, "model_id": VOICE_MODEL });
            Ok((format!("/v1/text-to-speech/{voice}"), body))
        }
        Capability::Effect => {
            let mut body = json!({ "text": ask.prompt });
            if let Some(millis) = ask.millis {
                body["duration_seconds"] = json!(f64::from(millis.clamp(500, 30_000)) / 1000.0);
            }
            Ok(("/v1/sound-generation".into(), body))
        }
        Capability::Music => {
            let mut body = json!({ "prompt": ask.prompt });
            if let Some(millis) = ask.millis {
                body["music_length_ms"] = json!(millis.clamp(3_000, 600_000));
            }
            Ok(("/v1/music".into(), body))
        }
        Capability::Text | Capability::Image => Err(ProviderError::Unsupported),
    }
}

impl Provider for ElevenLabs {
    fn probe(&self) -> Reply<'_, Probe> {
        Box::pin(async move {
            let key = self.key.expose_secret();
            let (body, _) = self
                .web
                .send("/v1/user", key, |client, url| {
                    client.get(url).header("xi-api-key", key)
                })
                .await?;
            let user = parsed(&body)?;
            let plan = &user["subscription"];
            let said = format!(
                "abonnement {}, {} caractères utilisés sur {}",
                plan["tier"].as_str().unwrap_or("inconnu"),
                plan["character_count"].as_u64().unwrap_or(0),
                plan["character_limit"].as_u64().unwrap_or(0),
            );
            Ok(Probe {
                said,
                tools: Vec::new(),
            })
        })
    }

    fn sound<'a>(&'a self, ask: &'a SoundAsk) -> Reply<'a, Media> {
        Box::pin(self.make(ask))
    }
}

/// Le refus, tel qu'`ElevenLabs` l'écrit : un objet, une liste de champs
/// refusés (422), parfois une chaîne.
fn said(body: &[u8]) -> Said {
    let value: Value = serde_json::from_slice(body).unwrap_or_default();
    let detail = &value["detail"];
    let message = match detail {
        Value::Object(fields) => fields.get("message").and_then(Value::as_str),
        Value::Array(items) => items.first().and_then(|item| item["msg"].as_str()),
        Value::String(text) => Some(text.as_str()),
        _ => None,
    };
    Said {
        code: detail["status"].as_str().map(str::to_owned),
        message: message.map(str::to_owned),
    }
}
