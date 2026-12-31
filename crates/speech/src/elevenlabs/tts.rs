//! La synthèse, `POST /v1/text-to-speech/{voice_id}` : un MP3 sur disque,
//! sa forme et sa durée lues dans ses trames, le coût lu dans l'en-tête
//! `character-cost`.
//!
//! Le corps porte `text` et `model_id` ; `voice_settings.speed` seulement
//! quand la vitesse n'est pas `1`, pour que les réglages enregistrés de la
//! voix restent les siens. La sortie est `mp3_44100_128`, le format que le
//! service sert à tous les paliers — PCM et WAV à 44,1 kHz sont réservés
//! au palier Pro d'après sa documentation — quelle que soit la forme
//! demandée : [`SynthOutput::spec`] dit ce qu'on a eu, et c'est au
//! service (SV-107) de convertir (SV-061). Le coût est ce que le service
//! annonce dans `character-cost` ; sans l'en-tête, il n'est pas deviné.
//!
//! [`SynthOutput::spec`]: crate::SynthOutput::spec

use reqwest::header::HeaderMap;
use serde::Serialize;

use crate::error::Error;
use crate::http::Transport;
use crate::output;
use crate::synth::{Cost, CostUnit, SynthOutput};
use crate::synth_request::{AudioFormat, AudioSpec, SynthRequest};
use crate::voice::Provider;

use super::ElevenLabsConfig;
use super::mp3;

/// Le format demandé au service.
const OUTPUT_FORMAT: &str = "mp3_44100_128";
/// L'en-tête où le service annonce les caractères facturés.
const CHARACTER_COST_HEADER: &str = "character-cost";

/// Dit `req` avec sa voix, dans un MP3 sous `config.output_dir`.
///
/// # Errors
///
/// Celles du transport ; [`Error::UnexpectedResponse`] si le corps n'est
/// pas un MP3 ; [`Error::OutputUnwritable`] si le fichier ne s'écrit pas.
pub(super) fn synthesize(
    transport: &Transport,
    config: &ElevenLabsConfig,
    req: &SynthRequest,
) -> Result<SynthOutput, Error> {
    let body = serde_json::to_vec(&Body::from_request(config, req)).map_err(|source| {
        Error::UnexpectedResponse {
            provider: Provider::ElevenLabs,
            detail: format!("corps de requête : {source}"),
        }
    })?;
    let reply = transport.post_json(
        &["v1", "text-to-speech", req.voice().as_str()],
        &[("output_format", OUTPUT_FORMAT)],
        body,
    )?;
    let info = mp3::inspect(&reply.body)?;
    let path = output::write_output(&config.output_dir, req.voice(), "mp3", &reply.body)?;
    let cost = billed_characters(&reply.headers);
    tracing::info!(
        path = %path.display(),
        samples = info.samples,
        characters = cost.map(|cost| cost.units),
        "synthèse ElevenLabs rendue"
    );
    Ok(SynthOutput {
        path,
        spec: AudioSpec {
            sample_rate: info.sample_rate,
            channels: info.channels,
            format: AudioFormat::Mp3,
        },
        duration: output::duration(info.samples, info.sample_rate, &Provider::ElevenLabs)?,
        cost,
    })
}

/// Le corps de la requête, dans les noms du service.
#[derive(Serialize)]
struct Body<'a> {
    text: &'a str,
    model_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice_settings: Option<VoiceSettings>,
}

#[derive(Serialize)]
struct VoiceSettings {
    speed: f64,
}

impl<'a> Body<'a> {
    fn from_request(config: &'a ElevenLabsConfig, req: &'a SynthRequest) -> Self {
        let speed = req.speed();
        let voice_settings = (speed.num() != i64::from(speed.den().get())).then(|| {
            // La vitesse part en flottant : c'est le format du service, pas
            // le domaine, et un rapport de vitesse tient largement en `f64`.
            #[expect(clippy::cast_precision_loss)]
            let speed = speed.num() as f64 / f64::from(speed.den().get());
            VoiceSettings { speed }
        });
        Self {
            text: req.text(),
            model_id: &config.model_id,
            voice_settings,
        }
    }
}

/// `character-cost`, en caractères ; `None` sans l'en-tête ou s'il n'est
/// pas un entier.
fn billed_characters(headers: &HeaderMap) -> Option<Cost> {
    let units = headers
        .get(CHARACTER_COST_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<u64>().ok())?;
    Some(Cost {
        units,
        unit: CostUnit::Characters,
    })
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};
    use std::path::PathBuf;

    use reqwest::header::HeaderValue;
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
        SynthRequest::new("Добар дан", VoiceId::new("v"), speed, spec)
    }

    #[test]
    fn the_body_names_the_text_and_the_model_and_the_speed_only_when_it_differs() -> TestResult {
        let config = ElevenLabsConfig::new(PathBuf::from("out"));
        let plain =
            serde_json::to_string(&Body::from_request(&config, &request(Ratio::default())?))?;
        assert_eq!(
            plain,
            r#"{"text":"Добар дан","model_id":"eleven_multilingual_v2"}"#
        );
        let faster =
            serde_json::to_string(&Body::from_request(&config, &request(Ratio::new(11, 10)?)?))?;
        assert_eq!(
            faster,
            r#"{"text":"Добар дан","model_id":"eleven_multilingual_v2","voice_settings":{"speed":1.1}}"#
        );
        Ok(())
    }

    #[test]
    fn billed_characters_come_from_the_header_or_stay_unknown() {
        let mut headers = HeaderMap::new();
        assert_eq!(billed_characters(&headers), None);
        headers.insert(CHARACTER_COST_HEADER, HeaderValue::from_static(" 42 "));
        assert_eq!(
            billed_characters(&headers),
            Some(Cost {
                units: 42,
                unit: CostUnit::Characters
            })
        );
        headers.insert(CHARACTER_COST_HEADER, HeaderValue::from_static("beaucoup"));
        assert_eq!(billed_characters(&headers), None);
    }
}
