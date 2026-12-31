//! La forme d'un fichier audio que le moteur demande : fréquence, canaux,
//! conteneur. La transcription veut du WAV 16 kHz mono, la synthèse rend du
//! 48 kHz ; l'extraction (`ffmpeg_audio.rs`) produit l'une comme l'autre.
//!
//! `speech` porte la même forme dans sa requête de synthèse. `media` est en
//! dessous de `speech` : c'est ici qu'elle appartient, et les adaptateurs
//! de synthèse (SV-099, SV-100) la reprendront d'ici, ou convertiront.

use std::num::{NonZeroU8, NonZeroU32};

use serde::{Deserialize, Serialize};

/// Forme d'un fichier audio. Les deux conteneurs sont sans perte, en
/// 16 bits : ce qui en sort se rééchantillonne ou se transcrit sans avoir
/// subi une compression de plus.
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

/// Conteneur d'un fichier audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AudioFormat {
    /// PCM 16 bits petit-boutiste dans un conteneur WAV.
    Wav,
    /// FLAC, 16 bits.
    Flac,
}

impl AudioFormat {
    /// Extension du fichier, sans le point.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn each_format_names_its_extension() {
        assert_eq!(AudioFormat::Wav.extension(), "wav");
        assert_eq!(AudioFormat::Flac.extension(), "flac");
    }

    #[test]
    fn serializes_with_plain_numbers_and_the_format_name() -> TestResult {
        let spec = AudioSpec {
            sample_rate: NonZeroU32::new(16_000).ok_or("fréquence nulle")?,
            channels: NonZeroU8::new(1).ok_or("canal nul")?,
            format: AudioFormat::Wav,
        };
        let json = serde_json::to_string(&spec)?;
        assert_eq!(json, r#"{"sample_rate":16000,"channels":1,"format":"Wav"}"#);
        assert_eq!(serde_json::from_str::<AudioSpec>(&json)?, spec);
        Ok(())
    }

    #[test]
    fn refuses_a_zero_rate_or_channel_count_and_an_unknown_field() {
        for text in [
            r#"{"sample_rate":0,"channels":1,"format":"Wav"}"#,
            r#"{"sample_rate":48000,"channels":0,"format":"Flac"}"#,
            r#"{"sample_rate":48000,"channels":2,"format":"Flac","bits":24}"#,
        ] {
            assert!(serde_json::from_str::<AudioSpec>(text).is_err(), "{text}");
        }
    }
}
