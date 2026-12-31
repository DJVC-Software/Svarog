//! Où en est un rendu : ce que ffmpeg écrit dans un bloc `-progress`, lu
//! par le parseur (SV-078) et poussé dans le puits du port
//! ([`ProgressSink`](crate::ProgressSink)).

use serde::{Deserialize, Serialize};
use svarog_timeline::{Ratio, Timecode};

use super::percent::Percent;

/// Un bloc de progression.
///
/// Les mesures sont rationnelles, jamais flottantes (docs/INGENIERIE.md
/// § 2.3) : ffmpeg écrit `fps=24.97` et `speed=1.02x`, le parseur les lit
/// en fractions exactes. Elles manquent tant que ffmpeg n'a rien mesuré
/// (`speed=N/A` avant la première trame), comme le pourcentage tant que la
/// durée attendue n'est pas connue. Sérialisé champ à champ, le temps et
/// les rapports en `"num/den"` comme dans `timeline` : c'est la forme que
/// le serveur MCP montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    /// Trames encodées depuis le début.
    pub frame: u64,
    /// Cadence d'encodage mesurée, en trames par seconde.
    pub fps: Option<Ratio>,
    /// Instant de la sortie atteint.
    pub out_time: Timecode,
    /// Avancement ; `None` si la durée attendue n'est pas connue.
    pub percent: Option<Percent>,
    /// Vitesse par rapport au temps réel : `1/1` encode aussi vite que la
    /// vidéo se joue.
    pub speed: Option<Ratio>,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_measured_block_names_every_field_and_round_trips() -> TestResult {
        let progress = Progress {
            frame: 120,
            fps: Some(Ratio::new(2_497, 100)?),
            out_time: Timecode::new(24, 5)?,
            percent: Some(Percent::new(48)?),
            speed: Some(Ratio::new(51, 50)?),
        };
        let json = serde_json::to_string(&progress)?;
        assert_eq!(
            json,
            r#"{"frame":120,"fps":"2497/100","out_time":"24/5","percent":48,"speed":"51/50"}"#
        );
        assert_eq!(serde_json::from_str::<Progress>(&json)?, progress);
        Ok(())
    }

    #[test]
    fn a_block_before_the_first_measure_has_null_rates_and_round_trips() -> TestResult {
        let first = Progress {
            frame: 0,
            fps: None,
            out_time: Timecode::new(0, 1)?,
            percent: None,
            speed: None,
        };
        let json = serde_json::to_string(&first)?;
        assert_eq!(
            json,
            r#"{"frame":0,"fps":null,"out_time":"0/1","percent":null,"speed":null}"#
        );
        assert_eq!(serde_json::from_str::<Progress>(&json)?, first);
        Ok(())
    }

    #[test]
    fn json_refuses_a_float_rate_a_percent_above_one_hundred_and_an_unknown_field() {
        let refused =
            |json: &str| serde_json::from_str::<Progress>(json).map_err(|error| error.to_string());
        assert!(
            refused(r#"{"frame":1,"fps":24.97,"out_time":"0/1","percent":null,"speed":null}"#)
                .is_err(),
            "une cadence est une fraction, jamais un flottant"
        );
        assert!(
            refused(r#"{"frame":1,"fps":null,"out_time":"0/1","percent":200,"speed":null}"#)
                .is_err_and(|message| message.starts_with("avancement 200 % : attendu au plus 100")),
            "un bloc relu est aussi borné qu'un bloc construit"
        );
        assert!(
            refused(
                r#"{"frame":1,"fps":null,"out_time":"0/1","percent":null,"speed":null,"bitrate":"1k"}"#
            )
            .is_err_and(|message| message.starts_with("unknown field `bitrate`")),
            "le débit n'est pas rendu : il ne dit rien de l'avancement"
        );
    }
}
