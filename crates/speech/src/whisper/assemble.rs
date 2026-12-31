//! Un segment de whisper, lu en octets et en centisecondes, vers un
//! [`Segment`] du domaine.
//!
//! La confiance d'un mot est la probabilité de son token le moins sûr, et
//! celle d'une phrase la plus basse de ses tokens : le minimum ne demande
//! aucune arithmétique flottante, et un seul token douteux suffit à
//! rendre une transcription suspecte. La probabilité `f32` du moteur
//! n'entre qu'une fois, arrondie au millième ([`per_mille`]) ; le domaine
//! ne voit qu'un [`Ratio`] (ADR 0003, `confidence.rs`).

use svarog_timeline::Ratio;

use crate::confidence::Confidence;
use crate::error::Error;
use crate::segment::{Segment, Word};

use super::onsets;
use super::time::Span;
use super::words::{self, Token};

/// Millièmes : la précision gardée d'une probabilité du moteur.
const MILLE: u16 = 1000;

/// Un segment tel que whisper le rend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawSegment {
    /// Texte de la phrase, en octets.
    pub(super) text: Vec<u8>,
    pub(super) span: Span,
    /// Tous ses tokens, spéciaux compris.
    pub(super) tokens: Vec<Token>,
}

/// Le segment du domaine, avec ses mots si `with_words`, leurs débuts
/// recalés sur les `attacks` de l'audio qui tombent dans le segment
/// (`onsets.rs`) ; `None` pour une phrase vide, que whisper rend parfois
/// sur un silence.
///
/// # Errors
///
/// Celles de [`Segment::new`] ; les mots sont ramenés dans le segment
/// avant, rien ne devrait en sortir.
pub(super) fn segment(
    raw: &RawSegment,
    with_words: bool,
    attacks: &[i64],
) -> Result<Option<Segment>, Error> {
    let text = String::from_utf8_lossy(&raw.text).trim().to_owned();
    if text.is_empty() {
        return Ok(None);
    }
    let words = if with_words {
        let mut words = words::words(&raw.tokens);
        let first = attacks.partition_point(|at| *at < raw.span.start());
        let last = attacks.partition_point(|at| *at < raw.span.end());
        onsets::snap(&mut words, &attacks[first..last]);
        words
            .into_iter()
            .map(|word| Word {
                range: word.span.within(raw.span).range(),
                text: word.text,
                confidence: confidence(word.per_mille),
            })
            .collect()
    } else {
        Vec::new()
    };
    // Sans token dit, rien n'étaye la phrase : confiance nulle.
    let least = words::spoken(&raw.tokens)
        .map(|token| token.per_mille)
        .min()
        .unwrap_or(0);
    Segment::new(raw.span.range(), text, words, confidence(least)).map(Some)
}

/// Une probabilité du moteur en millièmes, arrondie au plus proche ; hors
/// de `[0, 1]`, ou `NaN`, elle est ramenée à la borne — le moteur ne doit
/// pas en rendre, le domaine n'en accepterait pas.
pub(super) fn per_mille(probability: f32) -> u16 {
    if probability.is_nan() {
        return 0;
    }
    let scaled = (probability.clamp(0.0, 1.0) * f32::from(MILLE)).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`scaled` est un entier de [0, 1000] : il tient dans un u16"
    )]
    let rounded = scaled as u16;
    rounded
}

/// `per_mille / 1000`, déjà borné à `1000`.
fn confidence(per_mille: u16) -> Confidence {
    let Ok(ratio) = Ratio::new(i64::from(per_mille.min(MILLE)), u32::from(MILLE)) else {
        unreachable!("numérateur positif, dénominateur constant non nul")
    };
    let Ok(confidence) = Confidence::new(ratio) else {
        unreachable!("numérateur borné au dénominateur : au plus 1")
    };
    confidence
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{TimeRange, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn token(text: &str, t0: i64, t1: i64, per_mille: u16) -> Token {
        Token {
            text: text.as_bytes().to_vec(),
            special: false,
            span: Span::new(t0, t1),
            per_mille,
        }
    }

    /// `[start, end)` en centisecondes, écrit à la main en `TimeRange`.
    fn hundredths(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
        Ok(TimeRange::new(
            Timecode::new(start, 100)?,
            Timecode::new(end - start, 100)?,
        )?)
    }

    fn reference() -> RawSegment {
        RawSegment {
            text: b" Bonjour, ceci".to_vec(),
            span: Span::new(0, 120),
            tokens: vec![
                Token {
                    special: true,
                    ..token("[_BEG_]", 0, 0, 1000)
                },
                token(" Bonjour", 0, 60, 900),
                token(",", 60, 62, 500),
                // whisper place le dernier token au-delà du segment.
                token(" ceci", 70, 130, 750),
            ],
        }
    }

    #[test]
    fn a_segment_carries_its_words_inside_its_range() -> TestResult {
        let segment = segment(&reference(), true, &[])?.ok_or("segment vide")?;
        assert_eq!(segment.text(), "Bonjour, ceci");
        assert_eq!(segment.range(), hundredths(0, 120)?);
        let words: Vec<_> = segment
            .words()
            .iter()
            .map(|word| (word.text.as_str(), word.range, word.confidence.get()))
            .collect();
        assert_eq!(
            words,
            vec![
                ("Bonjour,", hundredths(0, 62)?, Ratio::new(1, 2)?),
                ("ceci", hundredths(70, 120)?, Ratio::new(3, 4)?),
            ]
        );
        assert_eq!(segment.confidence().get(), Ratio::new(1, 2)?);
        Ok(())
    }

    #[test]
    fn without_word_timestamps_a_segment_has_no_words() -> TestResult {
        let segment = segment(&reference(), false, &[])?.ok_or("segment vide")?;
        assert!(segment.words().is_empty());
        assert_eq!(segment.confidence().get(), Ratio::new(1, 2)?);
        Ok(())
    }

    #[test]
    fn a_blank_segment_is_dropped() -> TestResult {
        let blank = RawSegment {
            text: b"  ".to_vec(),
            span: Span::new(0, 100),
            tokens: vec![],
        };
        assert_eq!(segment(&blank, true, &[])?, None);
        Ok(())
    }

    #[test]
    fn a_probability_is_rounded_to_the_nearest_thousandth() {
        assert_eq!(per_mille(0.0), 0);
        assert_eq!(per_mille(1.0), 1000);
        assert_eq!(per_mille(0.5), 500);
        assert_eq!(per_mille(0.9994), 999);
        assert_eq!(per_mille(0.9996), 1000);
        assert_eq!(per_mille(0.0004), 0);
    }

    #[test]
    fn a_probability_out_of_bounds_is_brought_back_to_the_bound() {
        assert_eq!(per_mille(-0.2), 0);
        assert_eq!(per_mille(1.7), 1000);
        assert_eq!(per_mille(f32::INFINITY), 1000);
        assert_eq!(per_mille(f32::NEG_INFINITY), 0);
        assert_eq!(per_mille(f32::NAN), 0);
    }
}
