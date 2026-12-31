//! L'adaptateur contre un service factice (`wiremock`) : ce qu'il envoie,
//! ce qu'il fait des réponses, et que la clé — dans l'URL, ici — ne sort
//! jamais, ni dans le journal ni dans une erreur.
//!
//! Le serveur factice vit sur son propre fil ; les tests tournent sous
//! `#[tokio::test]` pour lui parler, et appellent le port depuis la tâche,
//! le cas le plus hostile pour un client bloquant.

use std::error::Error as StdError;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use svarog_platform::secret::SecretString;
use svarog_timeline::Ratio;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use crate::http::Endpoint;
use crate::synth_request::{AudioFormat, AudioSpec, SynthRequest};
use crate::voice::VoiceId;

use super::{GoogleTtsConfig, GoogleTtsSynthesizer};

mod refusal;
mod success;

type TestResult = Result<(), Box<dyn StdError>>;

const API_KEY: &str = "AIza-test-key-that-must-stay-secret";
const VOICE: &str = "sr-RS-Standard-A";

/// Un WAV PCM 16 bits mono à 48 kHz de `samples` échantillons nuls, tel
/// que le service le rend pour `LINEAR16`.
fn fake_wav(samples: u32) -> Vec<u8> {
    let data_len = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&48_000u32.to_le_bytes());
    bytes.extend_from_slice(&96_000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.extend(std::iter::repeat_n(
        0,
        usize::try_from(data_len).unwrap_or(0),
    ));
    bytes
}

fn output_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "svarog-speech-google-tts-{}-{name}",
        std::process::id()
    ))
}

fn synthesizer(
    server: &MockServer,
    dir: PathBuf,
) -> Result<GoogleTtsSynthesizer, Box<dyn StdError>> {
    let endpoint = Endpoint {
        base_url: server.uri().parse()?,
        timeout: Duration::from_secs(10),
        max_response_bytes: 64 * 1024,
        attempts: 3,
    };
    Ok(GoogleTtsSynthesizer::with_endpoint(
        endpoint,
        SecretString::new(API_KEY),
        GoogleTtsConfig::new(dir),
    )?)
}

fn request(text: &str) -> Result<SynthRequest, Box<dyn StdError>> {
    let spec = AudioSpec {
        sample_rate: NonZeroU32::try_from(48_000)?,
        channels: NonZeroU8::MIN,
        format: AudioFormat::Wav,
    };
    Ok(SynthRequest::new(
        text,
        VoiceId::new(VOICE),
        Ratio::default(),
        spec,
    )?)
}

fn tts_mock() -> MockBuilder {
    Mock::given(method("POST"))
        .and(path("/v1/text:synthesize"))
        .and(query_param("key", API_KEY))
        .and(header("content-type", "application/json"))
        .and(body_json(serde_json::json!({
            "input": { "text": "Добар дан" },
            "voice": { "languageCode": "sr-RS", "name": VOICE },
            "audioConfig": { "audioEncoding": "LINEAR16", "sampleRateHertz": 48_000 },
        })))
}

fn wav_reply(samples: u32) -> ResponseTemplate {
    let body = serde_json::json!({ "audioContent": STANDARD.encode(fake_wav(samples)) });
    ResponseTemplate::new(200).set_body_json(body)
}
