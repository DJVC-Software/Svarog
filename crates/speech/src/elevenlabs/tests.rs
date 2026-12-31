//! L'adaptateur contre un service factice (`wiremock`) : ce qu'il envoie,
//! ce qu'il fait des réponses, et que la clé ne sort jamais.
//!
//! Le serveur factice vit sur son propre fil ; les tests tournent sous
//! `#[tokio::test]` pour lui parler, et appellent le port depuis la tâche,
//! le cas le plus hostile pour un client bloquant.

use std::error::Error as StdError;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::PathBuf;
use std::time::Duration;

use svarog_platform::secret::SecretString;
use svarog_timeline::Ratio;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use crate::http::Endpoint;
use crate::synth_request::{AudioFormat, AudioSpec, SynthRequest};
use crate::voice::VoiceId;

use super::{ElevenLabsConfig, ElevenLabsSynthesizer};

mod refusal;
mod success;

type TestResult = Result<(), Box<dyn StdError>>;

const API_KEY: &str = "sk-test-key-that-must-stay-secret";
/// En-tête MPEG-1 Layer III, 128 kbit/s, 44,1 kHz, mono, sans bourrage :
/// 417 octets par trame, 1 152 échantillons.
const FRAME_HEADER: [u8; 4] = [0xFF, 0xFB, 0x90, 0xC0];
const FRAME_LEN: usize = 417;

fn fake_mp3(frames: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(frames * FRAME_LEN);
    for _ in 0..frames {
        bytes.extend_from_slice(&FRAME_HEADER);
        bytes.extend(std::iter::repeat_n(0, FRAME_LEN - FRAME_HEADER.len()));
    }
    bytes
}

fn output_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "svarog-speech-elevenlabs-{}-{name}",
        std::process::id()
    ))
}

fn synthesizer(
    server: &MockServer,
    dir: PathBuf,
) -> Result<ElevenLabsSynthesizer, Box<dyn StdError>> {
    let endpoint = Endpoint {
        base_url: server.uri().parse()?,
        timeout: Duration::from_secs(10),
        max_response_bytes: 8 * 1024,
        attempts: 3,
    };
    Ok(ElevenLabsSynthesizer::with_endpoint(
        endpoint,
        SecretString::new(API_KEY),
        ElevenLabsConfig::new(dir),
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
        VoiceId::new("21m00Tcm4TlvDq8ikWAM"),
        Ratio::default(),
        spec,
    )?)
}

fn tts_mock() -> MockBuilder {
    Mock::given(method("POST"))
        .and(path("/v1/text-to-speech/21m00Tcm4TlvDq8ikWAM"))
        .and(query_param("output_format", "mp3_44100_128"))
        .and(header("xi-api-key", API_KEY))
        .and(header("content-type", "application/json"))
        .and(body_json(serde_json::json!({
            "text": "Добар дан",
            "model_id": "eleven_multilingual_v2",
        })))
}

fn mp3_reply(frames: usize) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_raw(fake_mp3(frames), "audio/mpeg")
        .insert_header("character-cost", "9")
}
