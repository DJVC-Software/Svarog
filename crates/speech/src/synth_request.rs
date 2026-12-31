//! Requête de synthèse : un texte, une voix, une vitesse, un format de sortie.
//!
//! Le texte porte la seule règle : il dit quelque chose et tient dans une
//! requête — au plus 5 000 caractères, la borne que les services distants
//! ont en commun. Au-delà, c'est à l'appelant de découper aux phrases, pas au
//! moteur de tronquer. La règle vit dans [`SynthRequest::new`], que la
//! désérialisation emprunte : l'outil MCP `synthesize` reçoit sa requête
//! d'un agent, et elle ne passe pas outre.

use std::num::{NonZeroU8, NonZeroU32};

use serde::{Deserialize, Serialize};
use svarog_timeline::Ratio;

use crate::error::Error;
use crate::voice::VoiceId;

/// Caractères, pas octets : une phrase en cyrillique en pèse deux par lettre
/// et n'est pas plus longue pour autant.
const MAX_TEXT_CHARS: usize = 5_000;

/// Ce qu'on demande à un [`Synthesizer`](crate::Synthesizer).
///
/// Sérialisée par ses quatre champs sous leur nom, relue par
/// [`SynthRequest::new`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct SynthRequest {
    text: String,
    voice: VoiceId,
    speed: Ratio,
    output_spec: AudioSpec,
}

impl SynthRequest {
    /// Construit la requête ; `speed` vaut `1` pour la vitesse propre de la
    /// voix, ce que chaque moteur admet autour est à lui.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyText`] si `text` est vide ou ne contient que des blancs ;
    /// [`Error::TextTooLong`] au-delà de 5 000 caractères.
    pub fn new(
        text: impl Into<String>,
        voice: VoiceId,
        speed: Ratio,
        output_spec: AudioSpec,
    ) -> Result<Self, Error> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(Error::EmptyText);
        }
        let len = text.chars().count();
        if len > MAX_TEXT_CHARS {
            return Err(Error::TextTooLong {
                len,
                max: MAX_TEXT_CHARS,
            });
        }
        Ok(Self {
            text,
            voice,
            speed,
            output_spec,
        })
    }

    /// Le texte à dire, tel que reçu.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// La voix qui le dit.
    #[must_use]
    pub fn voice(&self) -> &VoiceId {
        &self.voice
    }

    /// Vitesse relative à celle de la voix : `1` la garde, `2` la double.
    #[must_use]
    pub const fn speed(&self) -> Ratio {
        self.speed
    }

    /// Forme du fichier attendu.
    #[must_use]
    pub const fn output_spec(&self) -> AudioSpec {
        self.output_spec
    }
}

/// Forme d'un fichier audio : celle que la requête demande, celle que la
/// sortie a ([`SynthOutput::spec`](crate::SynthOutput::spec)). Ce qu'un
/// moteur ne sait pas produire tel quel, il le rend dans la forme qu'il
/// sait, et le service (SV-107) convertit (SV-061) avant l'ajustement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioSpec {
    /// Échantillons par seconde et par canal.
    pub sample_rate: NonZeroU32,
    /// Nombre de canaux.
    pub channels: NonZeroU8,
    /// Conteneur du fichier.
    pub format: AudioFormat,
}

/// Conteneur d'un fichier audio. Le pipeline demande du sans perte, WAV ou
/// FLAC, parce que l'ajustement de durée (SV-103) rééchantillonne ensuite ;
/// le MP3 est ce qu'un service distant rend (SV-100), à convertir avant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioFormat {
    /// PCM dans un conteneur WAV.
    Wav,
    /// FLAC.
    Flac,
    /// MPEG-1/2 Layer III, avec perte.
    Mp3,
}

/// Ce qui s'écrit d'une [`SynthRequest`] : ses quatre champs, sous le nom du
/// type.
#[derive(Serialize, Deserialize)]
#[serde(rename = "SynthRequest", deny_unknown_fields)]
struct Fields {
    text: String,
    voice: VoiceId,
    speed: Ratio,
    output_spec: AudioSpec,
}

impl From<SynthRequest> for Fields {
    fn from(req: SynthRequest) -> Self {
        Self {
            text: req.text,
            voice: req.voice,
            speed: req.speed,
            output_spec: req.output_spec,
        }
    }
}

impl TryFrom<Fields> for SynthRequest {
    type Error = Error;

    fn try_from(fields: Fields) -> Result<Self, Error> {
        Self::new(fields.text, fields.voice, fields.speed, fields.output_spec)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// WAV 48 kHz mono : la sortie de référence du pipeline (SV-061).
    fn wav_48k_mono() -> Result<AudioSpec, Box<dyn StdError>> {
        Ok(AudioSpec {
            sample_rate: NonZeroU32::try_from(48_000)?,
            channels: NonZeroU8::try_from(1)?,
            format: AudioFormat::Wav,
        })
    }

    fn request(text: &str) -> Result<SynthRequest, Error> {
        let spec = AudioSpec {
            sample_rate: NonZeroU32::MIN,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Flac,
        };
        SynthRequest::new(text, VoiceId::new("v"), Ratio::default(), spec)
    }

    #[test]
    fn new_keeps_every_field_as_given() -> TestResult {
        let spec = wav_48k_mono()?;
        let req = SynthRequest::new("Добар дан", VoiceId::new("sr"), Ratio::new(9, 10)?, spec)?;
        assert_eq!(req.text(), "Добар дан");
        assert_eq!(req.voice().as_str(), "sr");
        assert_eq!(req.speed(), Ratio::new(9, 10)?);
        assert_eq!(req.output_spec(), spec);
        Ok(())
    }

    #[test]
    fn new_counts_characters_not_bytes_up_to_five_thousand() -> TestResult {
        let latin = "a".repeat(5_000);
        assert_eq!(request(&latin)?.text().len(), 5_000);
        // 3 000 lettres cyrilliques pèsent 6 000 octets : admises.
        let cyrillic = "д".repeat(3_000);
        assert_eq!(request(&cyrillic)?.text().len(), 6_000);
        Ok(())
    }

    #[test]
    fn new_refuses_an_empty_or_blank_text() {
        for text in ["", " ", "\n\t "] {
            assert_eq!(request(text), Err(Error::EmptyText), "{text:?}");
        }
        assert_eq!(
            request("").map_err(|error| error.to_string()),
            Err("texte à synthétiser vide".to_owned())
        );
    }

    #[test]
    fn new_refuses_more_than_five_thousand_characters() {
        let refused = request(&"д".repeat(5_001));
        assert_eq!(
            refused,
            Err(Error::TextTooLong {
                len: 5_001,
                max: 5_000
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("texte à synthétiser de 5001 caractères, au plus 5000".to_owned())
        );
    }

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let req = SynthRequest::new(
            "Bonjour",
            VoiceId::new("fr_FR-siwis-medium"),
            Ratio::default(),
            wav_48k_mono()?,
        )?;
        let json = serde_json::to_string(&req)?;
        assert_eq!(
            json,
            concat!(
                r#"{"text":"Bonjour","voice":"fr_FR-siwis-medium","speed":"1/1","#,
                r#""output_spec":{"sample_rate":48000,"channels":1,"format":"Wav"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<SynthRequest>(&json)?, req);
        Ok(())
    }

    #[test]
    fn json_refuses_a_blank_text_a_zero_channel_count_and_an_unknown_field() {
        let refused = |json: &str| {
            serde_json::from_str::<SynthRequest>(json).map_err(|error| error.to_string())
        };
        let spec = r#"{"sample_rate":48000,"channels":1,"format":"Wav"}"#;
        assert!(
            refused(&format!(
                r#"{{"text":" ","voice":"v","speed":"1/1","output_spec":{spec}}}"#
            ))
            .is_err_and(|message| message.starts_with("texte à synthétiser vide")),
            "un agent n'échappe pas à la règle"
        );
        assert!(
            refused(concat!(
                r#"{"text":"Bonjour","voice":"v","speed":"1/1","#,
                r#""output_spec":{"sample_rate":48000,"channels":0,"format":"Wav"}}"#
            ))
            .is_err_and(|message| message.starts_with("invalid value: integer `0`")),
            "zéro canal n'est pas un fichier audio"
        );
        assert!(
            refused(&format!(
                r#"{{"text":"Bonjour","voice":"v","speed":"1/1","output_spec":{spec},"ssml":true}}"#
            ))
            .is_err_and(|message| message.starts_with("unknown field `ssml`")),
            "le balisage est l'affaire de l'adaptateur"
        );
    }
}
