//! La synthèse, `POST /v1/text:synthesize` : un WAV sur disque, sa forme
//! et sa durée lues dans son en-tête, le coût compté en caractères.
//!
//! Le corps porte `input.text`, `voice` — le `name` demandé et son
//! `languageCode`, que le service exige à côté du nom et qui s'y lit :
//! `sr-RS` pour `sr-RS-Standard-A`, `cmn-CN` pour `cmn-CN-Wavenet-A`, les
//! deux premiers segments — et `audioConfig` : `LINEAR16` à 48 kHz, la
//! forme que le pipeline veut, et `speakingRate` seulement quand la
//! vitesse n'est pas `1`. Le service répond `audioContent`, le WAV en
//! base64. Le coût est la longueur du texte en caractères : le service
//! facture au caractère et ne l'écrit dans aucun en-tête, c'est un calcul
//! local.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::http::Transport;
use crate::output;
use crate::synth::{Cost, CostUnit, SynthOutput};
use crate::synth_request::{AudioFormat, AudioSpec, SynthRequest};
use crate::voice::Provider;

use super::GoogleTtsConfig;
use super::wav;

/// PCM 16 bits, avec en-tête WAV.
const AUDIO_ENCODING: &str = "LINEAR16";
/// La fréquence du pipeline (docs/INGENIERIE.md § 2.3) ; le service
/// rééchantillonne une voix qui parle à une autre.
const SAMPLE_RATE_HERTZ: u32 = 48_000;

/// Dit `req` avec sa voix, dans un WAV sous `config.output_dir`.
///
/// # Errors
///
/// Celles du transport ; [`Error::UnexpectedResponse`] si le corps n'est
/// pas `{"audioContent": …}` en base64 d'un WAV ; [`Error::OutputUnwritable`]
/// si le fichier ne s'écrit pas.
pub(super) fn synthesize(
    transport: &Transport,
    config: &GoogleTtsConfig,
    req: &SynthRequest,
) -> Result<SynthOutput, Error> {
    let unexpected = |detail: String| Error::UnexpectedResponse {
        provider: Provider::GoogleTts,
        detail,
    };
    let body = serde_json::to_vec(&Body::from_request(req))
        .map_err(|source| unexpected(format!("corps de requête : {source}")))?;
    let reply = transport.post_json(&["v1", "text:synthesize"], &[], body)?;
    let audio = audio_content(&reply.body)?;
    let info = wav::inspect(&audio)?;
    let path = output::write_output(&config.output_dir, req.voice(), "wav", &audio)?;
    let cost = billed_characters(req.text());
    tracing::info!(
        path = %path.display(),
        samples = info.samples,
        characters = cost.units,
        "synthèse Google TTS rendue"
    );
    Ok(SynthOutput {
        path,
        spec: AudioSpec {
            sample_rate: info.sample_rate,
            channels: info.channels,
            format: AudioFormat::Wav,
        },
        duration: output::duration(info.samples, info.sample_rate, &Provider::GoogleTts)?,
        cost: Some(cost),
    })
}

/// Le corps de la requête, dans les noms du service.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Body<'a> {
    input: Input<'a>,
    voice: VoiceSelection<'a>,
    audio_config: AudioConfig,
}

#[derive(Serialize)]
struct Input<'a> {
    text: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceSelection<'a> {
    language_code: &'a str,
    name: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioConfig {
    audio_encoding: &'static str,
    sample_rate_hertz: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    speaking_rate: Option<f64>,
}

impl<'a> Body<'a> {
    fn from_request(req: &'a SynthRequest) -> Self {
        let speed = req.speed();
        let speaking_rate = (speed.num() != i64::from(speed.den().get())).then(|| {
            // La vitesse part en flottant : c'est le format du service, pas
            // le domaine, et un rapport de vitesse tient largement en `f64`.
            #[expect(clippy::cast_precision_loss)]
            let rate = speed.num() as f64 / f64::from(speed.den().get());
            rate
        });
        let name = req.voice().as_str();
        Self {
            input: Input { text: req.text() },
            voice: VoiceSelection {
                language_code: language_code(name),
                name,
            },
            audio_config: AudioConfig {
                audio_encoding: AUDIO_ENCODING,
                sample_rate_hertz: SAMPLE_RATE_HERTZ,
                speaking_rate,
            },
        }
    }
}

/// Les deux premiers segments du nom d'une voix, où le service écrit sa
/// langue ; le nom entier s'il en a moins, et c'est au service de le
/// refuser.
fn language_code(name: &str) -> &str {
    match name.match_indices('-').nth(1) {
        Some((end, _)) => &name[..end],
        None => name,
    }
}

/// Le corps de la réponse, dans ce qu'on en lit.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audio {
    audio_content: String,
}

/// Le WAV, décodé de `audioContent`.
fn audio_content(body: &[u8]) -> Result<Vec<u8>, Error> {
    let unexpected = |detail: String| Error::UnexpectedResponse {
        provider: Provider::GoogleTts,
        detail,
    };
    let audio: Audio = serde_json::from_slice(body)
        .map_err(|source| unexpected(format!("réponse illisible : {source}")))?;
    STANDARD
        .decode(audio.audio_content)
        .map_err(|source| unexpected(format!("audioContent : {source}")))
}

/// Caractères du texte soumis, ce que le service facture.
fn billed_characters(text: &str) -> Cost {
    Cost {
        units: u64::try_from(text.chars().count()).unwrap_or(u64::MAX),
        unit: CostUnit::Characters,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};

    use svarog_timeline::Ratio;

    use crate::voice::VoiceId;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn request(speed: Ratio) -> Result<SynthRequest, Error> {
        let spec = AudioSpec {
            sample_rate: NonZeroU32::MIN,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Wav,
        };
        SynthRequest::new("Добар дан", VoiceId::new("sr-RS-Standard-A"), speed, spec)
    }

    #[test]
    fn the_body_names_the_text_the_voice_and_the_rate_only_when_it_differs() -> TestResult {
        let plain = serde_json::to_string(&Body::from_request(&request(Ratio::default())?))?;
        assert_eq!(
            plain,
            concat!(
                r#"{"input":{"text":"Добар дан"},"#,
                r#""voice":{"languageCode":"sr-RS","name":"sr-RS-Standard-A"},"#,
                r#""audioConfig":{"audioEncoding":"LINEAR16","sampleRateHertz":48000}}"#
            )
        );
        let faster = serde_json::to_string(&Body::from_request(&request(Ratio::new(11, 10)?)?))?;
        assert!(
            faster.ends_with(r#""sampleRateHertz":48000,"speakingRate":1.1}}"#),
            "{faster}"
        );
        Ok(())
    }

    #[test]
    fn the_language_code_is_the_head_of_the_voice_name() {
        assert_eq!(language_code("sr-RS-Standard-A"), "sr-RS");
        assert_eq!(language_code("cmn-CN-Wavenet-A"), "cmn-CN");
        assert_eq!(language_code("en-US-Chirp3-HD-Aoede"), "en-US");
        assert_eq!(language_code("sr-RS"), "sr-RS");
        assert_eq!(language_code("voix"), "voix");
    }

    #[test]
    fn the_audio_is_decoded_from_the_reply_or_refused_with_the_reason() {
        let decoded = audio_content(br#"{"audioContent":"UklGRg=="}"#);
        assert_eq!(decoded, Ok(b"RIFF".to_vec()));
        let detail = |body: &[u8]| match audio_content(body) {
            Err(Error::UnexpectedResponse { detail, .. }) => detail,
            other => format!("{other:?}"),
        };
        assert!(
            detail(br#"{"audio":"UklGRg=="}"#).starts_with("réponse illisible : missing field"),
            "{}",
            detail(br#"{"audio":"UklGRg=="}"#)
        );
        assert!(
            detail(br#"{"audioContent":"pas du base64!"}"#).starts_with("audioContent : "),
            "{}",
            detail(br#"{"audioContent":"pas du base64!"}"#)
        );
    }

    #[test]
    fn the_cost_counts_characters_not_bytes() {
        assert_eq!(
            billed_characters("Добар дан"),
            Cost {
                units: 9,
                unit: CostUnit::Characters
            }
        );
    }
}
