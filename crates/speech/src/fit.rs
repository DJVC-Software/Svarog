//! Ajuster une synthèse à son segment (SV-103) : ce que l'appelant règle
//! et ce qu'il reçoit.
//!
//! Une phrase serbe ne dure pas le temps de la phrase française. Le
//! rapport entre la durée du fichier rendu et celle du segment dit quoi
//! faire, et la [`FitPolicy`] fixe jusqu'où on accélère une voix avant de
//! renoncer : au plus `atempo_max`, `atempo` seul — un rééchantillonnage
//! qui garde la hauteur et reste propre sur une petite avance ; au plus
//! `rubberband_max`, `rubberband` quand ffmpeg l'a, qui étire mieux mais
//! n'est pas dans toutes ses constructions, sinon `atempo` encore ;
//! au-delà, [`FitOutput::Overflow`] : rien n'est écrit, l'appelant
//! reformule ou décale. Une synthèse plus courte n'est pas ralentie, elle
//! est complétée de silence : une pause s'entend moins qu'une voix
//! traînante. L'adaptateur qui mesure, décide, lance ffmpeg et écrit le
//! fichier est [`FfmpegFitter`](crate::FfmpegFitter) (feature `ffmpeg`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svarog_timeline::{Ratio, Timecode};

use crate::synth_request::AudioSpec;

/// Jusqu'où on accélère une voix avant de renoncer.
///
/// Les deux bornes sont des rapports `durée rendue / durée du segment` ;
/// en deçà de `1` rien n'est accéléré. Sérialisée par ses deux champs, en
/// fractions `"num/den"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitPolicy {
    /// Au plus ce rapport, `atempo` seul ; `11/10` par défaut.
    pub atempo_max: Ratio,
    /// Au plus ce rapport, `rubberband` quand ffmpeg l'a, sinon `atempo`
    /// encore ; `5/4` par défaut. Au-delà, [`FitOutput::Overflow`].
    pub rubberband_max: Ratio,
}

impl Default for FitPolicy {
    /// Dix pour cent en `atempo`, un quart en `rubberband` : les seuils
    /// du ticket.
    fn default() -> Self {
        Self {
            atempo_max: bound(11, 10),
            rubberband_max: bound(5, 4),
        }
    }
}

// `Ratio::new` ne refuse qu'un dénominateur nul ou un numérateur négatif ;
// les deux seuils sont écrits en clair au-dessus, 11/10 et 5/4.
fn bound(num: i64, den: u32) -> Ratio {
    match Ratio::new(num, den) {
        Ok(ratio) => ratio,
        Err(_) => unreachable!("un seuil positif à dénominateur non nul se construit"),
    }
}

/// Ce que l'ajustement a produit.
///
/// Sérialisé sous le nom de la variante, ses champs sous leur nom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum FitOutput {
    /// Le fichier ajusté : la durée du segment, à l'échantillon près.
    Fitted {
        /// WAV écrit à côté de la synthèse, suffixé `-fit`. Il appartient à
        /// l'appelant.
        path: PathBuf,
        /// Forme mesurée sur le fichier écrit : un WAV, PCM 16 bits, à la
        /// fréquence et aux canaux de la synthèse — pas
        /// [`SynthOutput::spec`](crate::SynthOutput::spec), qui décrivait
        /// l'entrée, un MP3 ou un FLAC 24 bits par exemple.
        spec: AudioSpec,
        /// Durée mesurée sur le fichier écrit.
        duration: Timecode,
        /// Combien la voix a été accélérée : `1` quand elle n'a été que
        /// complétée de silence.
        stretched_by: Ratio,
    },
    /// La synthèse déborde du segment de plus que la politique n'admet :
    /// rien n'est écrit, et le rapport dit de combien.
    Overflow {
        /// `durée rendue / durée du segment`.
        ratio: Ratio,
    },
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};

    use crate::synth_request::AudioFormat;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_output_names_each_variant_and_round_trips() -> TestResult {
        let fitted = FitOutput::Fitted {
            path: PathBuf::from("out/0001-fit.wav"),
            spec: AudioSpec {
                sample_rate: NonZeroU32::try_from(48_000)?,
                channels: NonZeroU8::MIN,
                format: AudioFormat::Wav,
            },
            duration: Timecode::new(2, 1)?,
            stretched_by: Ratio::new(11, 10)?,
        };
        let json = serde_json::to_string(&fitted)?;
        assert_eq!(
            json,
            concat!(
                r#"{"Fitted":{"path":"out/0001-fit.wav","#,
                r#""spec":{"sample_rate":48000,"channels":1,"format":"Wav"},"#,
                r#""duration":"2/1","stretched_by":"11/10"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<FitOutput>(&json)?, fitted);
        let overflow = FitOutput::Overflow {
            ratio: Ratio::new(7, 5)?,
        };
        let json = serde_json::to_string(&overflow)?;
        assert_eq!(json, r#"{"Overflow":{"ratio":"7/5"}}"#);
        assert_eq!(serde_json::from_str::<FitOutput>(&json)?, overflow);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_on_the_output() {
        let refused = serde_json::from_str::<FitOutput>(concat!(
            r#"{"Fitted":{"path":"a.wav","#,
            r#""spec":{"sample_rate":48000,"channels":1,"format":"Wav"},"#,
            r#""duration":"2/1","stretched_by":"1/1","filter":"atempo"}}"#
        ))
        .map_err(|error| error.to_string());
        assert!(
            refused.is_err_and(|message| message.starts_with("unknown field `filter`")),
            "le filtre est l'affaire de l'adaptateur"
        );
    }

    #[test]
    fn the_policy_round_trips_and_refuses_an_unknown_field() -> TestResult {
        let policy = FitPolicy::default();
        let json = serde_json::to_string(&policy)?;
        assert_eq!(json, r#"{"atempo_max":"11/10","rubberband_max":"5/4"}"#);
        assert_eq!(serde_json::from_str::<FitPolicy>(&json)?, policy);
        let refused = serde_json::from_str::<FitPolicy>(
            r#"{"atempo_max":"11/10","rubberband_max":"5/4","pitch":"1/1"}"#,
        )
        .map_err(|error| error.to_string());
        assert!(
            refused.is_err_and(|message| message.starts_with("unknown field `pitch`")),
            "la hauteur n'est pas un réglage"
        );
        Ok(())
    }
}
