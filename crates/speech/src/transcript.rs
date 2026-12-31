//! Transcription d'un fichier audio : sa langue et ses segments.
//!
//! C'est ce que le pipeline de localisation consomme, et rien du format du
//! moteur qui l'a produite : des segments horodatés au mot, dans le temps
//! rationnel de `timeline`, et une langue BCP 47.

use serde::{Deserialize, Serialize};

use crate::language::LanguageTag;
use crate::segment::Segment;

/// Transcription complète d'un fichier audio.
///
/// Les champs sont publics : la seule règle, un mot dans son segment, est
/// celle de chaque [`Segment`]. Les segments sont dans l'ordre où le moteur
/// les a rendus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
    /// Langue de l'audio : celle demandée, ou celle que le moteur a détectée.
    pub language: LanguageTag,
    /// Phrases reconnues, chacune avec ses mots.
    pub segments: Vec<Segment>,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, TimeRange, Timecode};

    use crate::confidence::Confidence;
    use crate::segment::Word;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// `[start, start + duration)` en dixièmes de seconde.
    fn tenths(start: i64, duration: i64) -> Result<TimeRange, Box<dyn StdError>> {
        Ok(TimeRange::new(
            Timecode::new(start, 10)?,
            Timecode::new(duration, 10)?,
        )?)
    }

    fn word(text: &str, range: TimeRange) -> Result<Word, Box<dyn StdError>> {
        Ok(Word {
            range,
            text: text.to_owned(),
            confidence: Confidence::new(Ratio::new(1, 1)?)?,
        })
    }

    /// « Bonjour, ceci est un test » : deux segments, le second sans mots.
    fn reference() -> Result<Transcript, Box<dyn StdError>> {
        let sure = Confidence::new(Ratio::new(1, 1)?)?;
        let greeting = Segment::new(
            tenths(0, 8)?,
            "Bonjour,",
            vec![word("Bonjour,", tenths(0, 8)?)?],
            sure,
        )?;
        let claim = Segment::new(tenths(10, 15)?, "ceci est un test", vec![], sure)?;
        Ok(Transcript {
            language: LanguageTag::parse("fr")?,
            segments: vec![greeting, claim],
        })
    }

    #[test]
    fn json_names_the_language_and_the_segments_and_round_trips() -> TestResult {
        let transcript = reference()?;
        let json = serde_json::to_string(&transcript)?;
        // `Timecode::new` réduit : les dixièmes s'écrivent réduits.
        assert_eq!(
            json,
            concat!(
                r#"{"language":"fr","segments":["#,
                r#"{"range":{"start":"0/1","duration":"4/5"},"text":"Bonjour,","#,
                r#""words":[{"range":{"start":"0/1","duration":"4/5"},"text":"Bonjour,","#,
                r#""confidence":"1/1"}],"confidence":"1/1"},"#,
                r#"{"range":{"start":"1/1","duration":"3/2"},"text":"ceci est un test","#,
                r#""words":[],"confidence":"1/1"}]}"#
            )
        );
        assert_eq!(serde_json::from_str::<Transcript>(&json)?, transcript);
        Ok(())
    }

    #[test]
    fn json_refuses_a_word_outside_its_segment_anywhere_in_the_transcript() {
        let refused = serde_json::from_str::<Transcript>(concat!(
            r#"{"language":"fr","segments":["#,
            r#"{"range":{"start":"0/10","duration":"8/10"},"text":"Bonjour,","words":[],"#,
            r#""confidence":"1/1"},"#,
            r#"{"range":{"start":"10/10","duration":"15/10"},"text":"ceci","#,
            r#""words":[{"range":{"start":"9/10","duration":"5/10"},"text":"ceci","#,
            r#""confidence":"1/1"}],"confidence":"1/1"}]}"#
        ))
        .map_err(|error| error.to_string());
        // Les bornes de début gardent la base du fichier, les fins sont
        // recalculées et réduites : c'est la forme que `timeline` donne.
        // serde_json ajoute la position derrière un message imbriqué.
        assert!(
            refused.as_ref().is_err_and(|message| {
                message.starts_with("mot « ceci » [9/10, 7/5) hors du segment [10/10, 5/2)")
            }),
            "{refused:?}"
        );
    }

    #[test]
    fn json_refuses_an_invalid_language_and_an_unknown_field() {
        let refused = |json: &str| {
            serde_json::from_str::<Transcript>(json).map_err(|error| error.to_string())
        };
        assert!(
            refused(r#"{"language":"xx-YY-zz","segments":[]}"#).is_err_and(|message| {
                message.starts_with("« xx-YY-zz » n'est pas une étiquette de langue")
            }),
            "la règle de l'étiquette vaut depuis un fichier"
        );
        assert!(
            refused(r#"{"language":"fr","segments":[],"engine":"whisper"}"#)
                .is_err_and(|message| message.starts_with("unknown field `engine`")),
            "le moteur n'a pas sa place dans la transcription"
        );
    }
}
