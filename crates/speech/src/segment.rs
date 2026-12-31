//! Segment de transcription : une phrase horodatée, découpée en mots.
//!
//! Un mot est dit pendant son segment : son intervalle tient dans celui du
//! segment. C'est la règle qui rend les sous-titres (SV-097) et l'alignement
//! d'une voix synthétique (SV-103) calculables sans relire l'audio ; elle vit
//! dans [`Segment::new`], que la désérialisation emprunte.

use serde::{Deserialize, Serialize};
use svarog_timeline::TimeRange;

use crate::confidence::Confidence;
use crate::error::Error;

/// Mot reconnu, horodaté.
///
/// Les champs sont publics ; la règle — le mot tient dans son segment — est
/// celle de [`Segment::new`], qui possède les mots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    /// Intervalle pendant lequel le mot est dit.
    pub range: TimeRange,
    /// Le mot, tel que le moteur l'écrit.
    pub text: String,
    /// Confiance du moteur dans ce mot.
    pub confidence: Confidence,
}

/// Phrase dite pendant `range`, et ses mots, chacun dans `range`.
///
/// Sérialisé par ses quatre champs sous leur nom, relu par [`Segment::new`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Fields", into = "Fields")]
pub struct Segment {
    range: TimeRange,
    text: String,
    words: Vec<Word>,
    confidence: Confidence,
}

impl Segment {
    /// Construit le segment ; `words` peut être vide quand le moteur n'a pas
    /// horodaté les mots ([`TranscribeOptions::word_timestamps`](crate::TranscribeOptions::word_timestamps)).
    ///
    /// # Errors
    ///
    /// [`Error::WordOutsideSegment`] pour le premier mot dont l'intervalle
    /// sort de `range`.
    pub fn new(
        range: TimeRange,
        text: impl Into<String>,
        words: Vec<Word>,
        confidence: Confidence,
    ) -> Result<Self, Error> {
        if let Some(outside) = words.iter().find(|word| !within(word.range, range)) {
            return Err(Error::WordOutsideSegment {
                text: outside.text.clone(),
                word: outside.range,
                segment: range,
            });
        }
        Ok(Self {
            range,
            text: text.into(),
            words,
            confidence,
        })
    }

    /// Intervalle pendant lequel la phrase est dite.
    #[must_use]
    pub const fn range(&self) -> TimeRange {
        self.range
    }

    /// La phrase, telle que le moteur l'écrit.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Les mots, dans l'ordre où le moteur les a rendus ; vide sans
    /// horodatage au mot.
    #[must_use]
    pub fn words(&self) -> &[Word] {
        &self.words
    }

    /// Confiance du moteur dans la phrase.
    #[must_use]
    pub const fn confidence(&self) -> Confidence {
        self.confidence
    }
}

/// `inner ⊆ outer`, bornes comprises : un mot peut finir là où finit son
/// segment.
fn within(inner: TimeRange, outer: TimeRange) -> bool {
    outer.start() <= inner.start() && inner.end() <= outer.end()
}

/// Ce qui s'écrit d'un [`Segment`] : ses quatre champs, sous le nom du type.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Segment", deny_unknown_fields)]
struct Fields {
    range: TimeRange,
    text: String,
    words: Vec<Word>,
    confidence: Confidence,
}

impl From<Segment> for Fields {
    fn from(segment: Segment) -> Self {
        Self {
            range: segment.range,
            text: segment.text,
            words: segment.words,
            confidence: segment.confidence,
        }
    }
}

impl TryFrom<Fields> for Segment {
    type Error = Error;

    fn try_from(fields: Fields) -> Result<Self, Error> {
        Self::new(fields.range, fields.text, fields.words, fields.confidence)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// `[start, start + duration)` en secondes entières.
    fn seconds(start: i64, duration: i64) -> Result<TimeRange, Box<dyn StdError>> {
        Ok(TimeRange::new(
            Timecode::new(start, 1)?,
            Timecode::new(duration, 1)?,
        )?)
    }

    fn word(text: &str, range: TimeRange) -> Result<Word, Box<dyn StdError>> {
        Ok(Word {
            range,
            text: text.to_owned(),
            confidence: Confidence::new(Ratio::new(4, 5)?)?,
        })
    }

    #[test]
    fn new_accepts_words_that_fill_the_segment_to_its_bounds() -> TestResult {
        let range = seconds(1, 2)?;
        let words = vec![
            word("Bonjour", seconds(1, 1)?)?,
            word("test", seconds(2, 1)?)?,
        ];
        let segment = Segment::new(
            range,
            "Bonjour test",
            words.clone(),
            Confidence::new(Ratio::new(9, 10)?)?,
        )?;
        assert_eq!(segment.range(), range);
        assert_eq!(segment.text(), "Bonjour test");
        assert_eq!(segment.words(), words);
        assert_eq!(segment.confidence().get(), Ratio::new(9, 10)?);
        Ok(())
    }

    #[test]
    fn new_accepts_a_segment_without_word_timestamps() -> TestResult {
        let segment = Segment::new(
            seconds(0, 3)?,
            "Bonjour",
            vec![],
            Confidence::new(Ratio::new(1, 1)?)?,
        )?;
        assert!(segment.words().is_empty());
        Ok(())
    }

    #[test]
    fn new_refuses_a_word_that_ends_after_the_segment() -> TestResult {
        let segment = seconds(0, 2)?;
        let late = seconds(1, 2)?;
        let refused = Segment::new(
            segment,
            "Bonjour test",
            vec![word("Bonjour", seconds(0, 1)?)?, word("test", late)?],
            Confidence::new(Ratio::new(1, 1)?)?,
        );
        assert_eq!(
            refused,
            Err(Error::WordOutsideSegment {
                text: "test".to_owned(),
                word: late,
                segment,
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("mot « test » [1/1, 3/1) hors du segment [0/1, 2/1)".to_owned())
        );
        Ok(())
    }

    #[test]
    fn new_refuses_a_word_that_starts_before_the_segment() -> TestResult {
        let early = seconds(0, 1)?;
        let refused = Segment::new(
            seconds(1, 2)?,
            "Bonjour",
            vec![word("Bonjour", early)?],
            Confidence::new(Ratio::new(1, 1)?)?,
        );
        assert!(matches!(
            refused,
            Err(Error::WordOutsideSegment { word, .. }) if word == early
        ));
        Ok(())
    }

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let segment = Segment::new(
            seconds(0, 2)?,
            "Bonjour",
            vec![word("Bonjour", seconds(0, 1)?)?],
            Confidence::new(Ratio::new(9, 10)?)?,
        )?;
        let json = serde_json::to_string(&segment)?;
        assert_eq!(
            json,
            concat!(
                r#"{"range":{"start":"0/1","duration":"2/1"},"text":"Bonjour","#,
                r#""words":[{"range":{"start":"0/1","duration":"1/1"},"text":"Bonjour","#,
                r#""confidence":"4/5"}],"confidence":"9/10"}"#
            )
        );
        assert_eq!(serde_json::from_str::<Segment>(&json)?, segment);
        Ok(())
    }

    #[test]
    fn json_refuses_a_word_outside_its_segment_and_an_unknown_field() {
        let refused =
            |json: &str| serde_json::from_str::<Segment>(json).map_err(|error| error.to_string());
        assert_eq!(
            refused(concat!(
                r#"{"range":{"start":"0/1","duration":"1/1"},"text":"Bonjour","#,
                r#""words":[{"range":{"start":"0/1","duration":"2/1"},"text":"Bonjour","#,
                r#""confidence":"1/1"}],"confidence":"1/1"}"#
            )),
            Err("mot « Bonjour » [0/1, 2/1) hors du segment [0/1, 1/1)".to_owned()),
            "un fichier n'échappe pas à la règle"
        );
        assert!(
            refused(concat!(
                r#"{"range":{"start":"0/1","duration":"1/1"},"text":"Bonjour","words":[],"#,
                r#""confidence":"1/1","speaker":"A"}"#
            ))
            .is_err_and(|message| message.starts_with("unknown field `speaker`")),
            "un champ inconnu n'est pas ignoré en silence"
        );
    }
}
