//! Le placement sur des transcriptions en secondes rondes : chaque
//! intervalle attendu est écrit à la main, jamais recalculé par la règle.

use std::error::Error as StdError;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::confidence::Confidence;
use crate::segment::Word;

use super::super::path::Pairing::{self, Exact, Missing, Substituted};
use super::super::token::Token;
use super::{Span, place};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un mot rendu : son texte, son intervalle, sa confiance.
type Placed = (String, TimeRange, Ratio);

/// `[start, end)`, bornes en `num/den` secondes.
fn range(start: (i64, u32), end: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
    let start = Timecode::new(start.0, start.1)?;
    let end = Timecode::new(end.0, end.1)?;
    Ok(TimeRange::new(start, end.checked_sub(start)?)?)
}

/// `[start, end)` en secondes entières.
fn secs(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    range((start, 1), (end, 1))
}

fn heard(text: &str, range: TimeRange, sure: (i64, u32)) -> Result<Word, Box<dyn StdError>> {
    Ok(Word {
        range,
        text: text.to_owned(),
        confidence: Confidence::new(Ratio::new(sure.0, sure.1)?)?,
    })
}

fn tokens(texts: &[&str]) -> Vec<Token> {
    texts
        .iter()
        .map(|text| Token {
            text: (*text).to_owned(),
            key: text.to_lowercase(),
        })
        .collect()
}

/// `(texte, intervalle, confiance)` de chaque mot placé.
fn placed(
    expected: &[&str],
    pairings: &[Pairing],
    recognized: &[Word],
    span: TimeRange,
) -> Result<Vec<Placed>, Box<dyn StdError>> {
    let recognized: Vec<&Word> = recognized.iter().collect();
    let span: Span = (span.start(), span.end());
    Ok(place(&tokens(expected), pairings, &recognized, span)?
        .into_iter()
        .map(|word| (word.text, word.range, word.confidence.get()))
        .collect())
}

fn zero() -> Result<Ratio, Box<dyn StdError>> {
    Ok(Ratio::new(0, 1)?)
}

#[test]
fn an_exact_word_keeps_the_recognized_range_and_confidence() -> TestResult {
    let recognized = [heard("chat", secs(1, 2)?, (9, 10))?];
    let words = placed(&["Chat,"], &[Exact(0)], &recognized, secs(0, 3)?)?;
    assert_eq!(
        words,
        [("Chat,".to_owned(), secs(1, 2)?, Ratio::new(9, 10)?)]
    );
    Ok(())
}

#[test]
fn a_substituted_word_takes_the_recognized_range_with_zero_confidence() -> TestResult {
    let recognized = [heard("chas", secs(1, 2)?, (9, 10))?];
    let words = placed(&["chat"], &[Substituted(0)], &recognized, secs(0, 3)?)?;
    assert_eq!(words, [("chat".to_owned(), secs(1, 2)?, zero()?)]);
    Ok(())
}

#[test]
fn missing_words_share_the_gap_between_their_neighbours_equally() -> TestResult {
    let recognized = [
        heard("le", secs(0, 1)?, (1, 1))?,
        heard("dort", secs(4, 5)?, (1, 1))?,
    ];
    let words = placed(
        &["le", "petit", "chat", "dort"],
        &[Exact(0), Missing, Missing, Exact(1)],
        &recognized,
        secs(0, 5)?,
    )?;
    assert_eq!(
        words[1],
        ("petit".to_owned(), range((1, 1), (5, 2))?, zero()?)
    );
    assert_eq!(
        words[2],
        ("chat".to_owned(), range((5, 2), (4, 1))?, zero()?)
    );
    assert_eq!(words[3].1, secs(4, 5)?);
    Ok(())
}

#[test]
fn a_missing_first_word_opens_at_the_start_of_the_transcript() -> TestResult {
    let recognized = [heard("chat", secs(2, 3)?, (1, 1))?];
    let span = range((1, 2), (5, 1))?;
    let words = placed(&["le", "chat"], &[Missing, Exact(0)], &recognized, span)?;
    assert_eq!(words[0], ("le".to_owned(), range((1, 2), (2, 1))?, zero()?));
    Ok(())
}

#[test]
fn a_missing_last_word_closes_at_the_end_of_the_transcript() -> TestResult {
    let recognized = [heard("chat", secs(1, 2)?, (1, 1))?];
    let words = placed(
        &["chat", "dort"],
        &[Exact(0), Missing],
        &recognized,
        secs(0, 5)?,
    )?;
    assert_eq!(words[1], ("dort".to_owned(), secs(2, 5)?, zero()?));
    Ok(())
}

#[test]
fn nothing_placed_shares_the_whole_transcript() -> TestResult {
    let words = placed(
        &["le", "chat", "dort"],
        &[Missing, Missing, Missing],
        &[],
        secs(1, 4)?,
    )?;
    let ranges: Vec<TimeRange> = words.iter().map(|word| word.1).collect();
    assert_eq!(ranges, [secs(1, 2)?, secs(2, 3)?, secs(3, 4)?]);
    let zero = zero()?;
    assert!(words.iter().all(|word| word.2 == zero));
    Ok(())
}

#[test]
fn an_empty_gap_shares_the_union_of_the_neighbours() -> TestResult {
    let recognized = [
        heard("le", secs(0, 1)?, (1, 1))?,
        heard("chat", secs(1, 2)?, (1, 1))?,
    ];
    let words = placed(
        &["le", "petit", "chat"],
        &[Exact(0), Missing, Exact(1)],
        &recognized,
        secs(0, 5)?,
    )?;
    assert_eq!(words[1], ("petit".to_owned(), secs(0, 2)?, zero()?));
    Ok(())
}

#[test]
fn a_missing_first_word_before_speech_that_starts_with_its_neighbour_overlaps_it() -> TestResult {
    let recognized = [heard("chat", secs(1, 2)?, (1, 1))?];
    let words = placed(
        &["le", "chat"],
        &[Missing, Exact(0)],
        &recognized,
        secs(1, 5)?,
    )?;
    assert_eq!(words[0], ("le".to_owned(), secs(1, 2)?, zero()?));
    Ok(())
}

#[test]
fn a_reversed_gap_from_disordered_words_shares_the_union() -> TestResult {
    let recognized = [
        heard("le", secs(2, 3)?, (1, 1))?,
        heard("chat", secs(1, 2)?, (1, 1))?,
    ];
    let words = placed(
        &["le", "petit", "chat"],
        &[Exact(0), Missing, Exact(1)],
        &recognized,
        secs(0, 5)?,
    )?;
    assert_eq!(words[1], ("petit".to_owned(), secs(1, 3)?, zero()?));
    Ok(())
}
