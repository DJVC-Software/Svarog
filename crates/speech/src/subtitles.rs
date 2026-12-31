//! Sous-titres d'une transcription — SRT, VTT, ASS — et la découpe qu'ils
//! partagent.
//!
//! Un segment devient un ou plusieurs sous-titres. Son texte est replié à
//! [`MAX_LINE_CHARS`] caractères par ligne — des caractères Unicode, pas des
//! octets : une ligne cyrillique porte autant de lettres qu'une latine — sur
//! des frontières de mots, [`MAX_LINES`] lignes par sous-titre au plus
//! (`wrap.rs`). Un mot plus long que la ligne la tient entier : un
//! sous-titre ne coupe pas un mot. Un retour à la ligne dans le texte, celui
//! d'un fichier corrigé à la main et relu par `Transcript::from_srt`, est
//! gardé tel quel. Un segment sans texte ne fait aucun sous-titre.
//!
//! Le temps du segment se répartit entre ses sous-titres. Quand chaque mot
//! est horodaté, un sous-titre commence avec son premier mot ; sinon le
//! segment est partagé à parts égales. Les bornes se calculent en rationnel
//! exact (`i128`, jamais `f64`) et s'arrondissent une seule fois, à l'unité
//! du format — la milliseconde de SRT et VTT, le centième de ASS — au plus
//! proche, la moitié vers le haut, comme `Timecode::rescale_round`. Un
//! instant négatif s'écrit à zéro : aucun des trois formats n'a de signe.

use svarog_timeline::Timecode;

use crate::segment::Segment;
use crate::transcript::Transcript;

use self::wrap::Line;

#[cfg(test)]
mod reference;

mod ass;
mod srt;
mod vtt;
mod wrap;

pub use self::ass::AssStyle;

/// Largeur d'une ligne de sous-titre, en caractères.
const MAX_LINE_CHARS: usize = 42;

/// Lignes par sous-titre, au plus.
const MAX_LINES: usize = 2;

/// Un sous-titre : ses bornes et ses lignes, une ou deux.
struct Cue {
    start: Instant,
    end: Instant,
    lines: Vec<String>,
}

/// Les sous-titres de la transcription, dans l'ordre des segments.
fn cues(transcript: &Transcript) -> Vec<Cue> {
    transcript.segments.iter().flat_map(segment_cues).collect()
}

fn segment_cues(segment: &Segment) -> Vec<Cue> {
    let lines = wrap::lines(segment.text());
    let groups: Vec<&[Line]> = lines.chunks(MAX_LINES).collect();
    let bounds = boundaries(segment, &groups);
    groups
        .iter()
        .zip(bounds.iter().zip(bounds.iter().skip(1)))
        .map(|(group, (&start, &end))| Cue {
            start,
            end,
            lines: group.iter().map(|line| line.text.clone()).collect(),
        })
        .collect()
}

/// `n + 1` bornes pour `n` sous-titres : celles du segment aux deux bouts ;
/// entre deux sous-titres, le début du premier mot du second quand chaque
/// mot du texte a son horodatage, la part égale sinon.
fn boundaries(segment: &Segment, groups: &[&[Line]]) -> Vec<Instant> {
    let range = segment.range();
    let (start, end) = (Instant::from(range.start()), Instant::from(range.end()));
    let word_count: usize = groups
        .iter()
        .flat_map(|group| group.iter())
        .map(|line| line.words)
        .sum();
    let timed = segment.words().len() == word_count;
    let mut bounds = vec![start];
    let mut first_word = 0;
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            let at_word = segment.words().get(first_word).filter(|_| timed);
            bounds.push(at_word.map_or_else(
                || start.lerp(end, index, groups.len()),
                |word| Instant::from(word.range.start()),
            ));
        }
        first_word += group.iter().map(|line| line.words).sum::<usize>();
    }
    bounds.push(end);
    bounds
}

/// Instant en rationnel `i128` : `num / den` secondes, `den > 0`.
///
/// Les bornes d'un sous-titre s'y calculent sans déborder — un [`Timecode`]
/// tient dans `i64 / u32`, et les produits d'ici restent loin de `i128` —
/// et sans arrondir avant l'écriture.
#[derive(Debug, Clone, Copy)]
struct Instant {
    num: i128,
    den: i128,
}

/// Heures, minutes, secondes et fraction d'un [`Instant`], à l'unité du
/// format.
struct Clock {
    hours: i128,
    minutes: i128,
    seconds: i128,
    fraction: i128,
}

impl Instant {
    /// `self + (end - self) × k / n` : la `k`-ième borne d'un partage en
    /// `n` parts égales.
    fn lerp(self, end: Self, k: usize, n: usize) -> Self {
        // Un compte de sous-titres tient dans `u64`, donc dans `i128`.
        let (k, n) = (k as i128, n as i128);
        let span = end.num * self.den - self.num * end.den;
        Self {
            num: self.num * end.den * n + span * k,
            den: self.den * end.den * n,
        }
    }

    /// Nombre de `1/per_second` s au plus proche, la moitié vers le haut ;
    /// zéro pour un instant négatif.
    fn ticks(self, per_second: u32) -> i128 {
        if self.num < 0 {
            return 0;
        }
        (self.num * i128::from(per_second) + self.den / 2) / self.den
    }

    /// L'instant arrondi, lu sur une horloge : `fraction` est en
    /// `1/per_second` s.
    fn clock(self, per_second: u32) -> Clock {
        let ticks = self.ticks(per_second);
        let per_second = i128::from(per_second);
        let seconds = ticks / per_second;
        Clock {
            hours: seconds / 3_600,
            minutes: seconds / 60 % 60,
            seconds: seconds % 60,
            fraction: ticks % per_second,
        }
    }
}

impl From<Timecode> for Instant {
    fn from(at: Timecode) -> Self {
        Self {
            num: i128::from(at.num()),
            den: i128::from(at.den().get()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, TimeRange};

    use crate::confidence::Confidence;
    use crate::segment::Word;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn seconds(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
        let start = Timecode::new(start, 1)?;
        Ok(TimeRange::new(
            start,
            Timecode::new(end, 1)?.checked_sub(start)?,
        )?)
    }

    fn certain() -> Result<Confidence, Box<dyn StdError>> {
        Ok(Confidence::new(Ratio::new(1, 1)?)?)
    }

    fn word(text: &str, range: TimeRange) -> Result<Word, Box<dyn StdError>> {
        Ok(Word {
            range,
            text: text.to_owned(),
            confidence: certain()?,
        })
    }

    /// Bornes des sous-titres d'un segment, en millisecondes.
    fn bounds_ms(segment: &Segment) -> Vec<(i128, i128)> {
        segment_cues(segment)
            .iter()
            .map(|cue| (cue.start.ticks(1_000), cue.end.ticks(1_000)))
            .collect()
    }

    /// Dix-huit mots sur trois lignes : deux sous-titres.
    const THREE_LINES: &str = concat!(
        "un deux trois quatre cinq six sept huit neuf dix onze douze treize ",
        "quatorze quinze seize dix-sept dix-huit"
    );

    #[test]
    fn cues_split_the_segment_equally_without_word_times() -> TestResult {
        let segment = Segment::new(seconds(10, 16)?, THREE_LINES, vec![], certain()?)?;
        assert_eq!(bounds_ms(&segment), [(10_000, 13_000), (13_000, 16_000)]);
        let cues = segment_cues(&segment);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues.first().map(|cue| cue.lines.len()), Some(2));
        assert_eq!(cues.last().map(|cue| cue.lines.len()), Some(1));
        Ok(())
    }

    #[test]
    fn cues_start_with_their_first_word_when_every_word_is_timed() -> TestResult {
        // Dix-huit mots, un par seconde dès 10 s : « seize », le seizième,
        // ouvre la troisième ligne et donc le second sous-titre, à 25 s.
        let words = THREE_LINES
            .split_whitespace()
            .enumerate()
            .map(|(index, text)| {
                let start = 10 + i64::try_from(index)?;
                word(text, seconds(start, start + 1)?)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let segment = Segment::new(seconds(10, 30)?, THREE_LINES, words, certain()?)?;
        assert_eq!(bounds_ms(&segment), [(10_000, 25_000), (25_000, 30_000)]);
        Ok(())
    }

    #[test]
    fn cues_fall_back_to_equal_parts_when_the_words_do_not_match_the_text() -> TestResult {
        let one_word = vec![word("un", seconds(10, 11)?)?];
        let segment = Segment::new(seconds(10, 16)?, THREE_LINES, one_word, certain()?)?;
        assert_eq!(bounds_ms(&segment), [(10_000, 13_000), (13_000, 16_000)]);
        Ok(())
    }

    #[test]
    fn a_segment_without_text_makes_no_cue() -> TestResult {
        let segment = Segment::new(seconds(0, 1)?, "  \n ", vec![], certain()?)?;
        assert!(segment_cues(&segment).is_empty());
        Ok(())
    }

    #[test]
    fn ticks_round_half_up_and_clamp_a_negative_instant_to_zero() -> TestResult {
        let third = Instant::from(Timecode::new(1, 3)?);
        assert_eq!(third.ticks(1_000), 333);
        assert_eq!(Instant::from(Timecode::new(2, 3)?).ticks(1_000), 667);
        assert_eq!(
            Instant::from(Timecode::new(1, 200)?).ticks(100),
            1,
            "0,5 cs → 1"
        );
        assert_eq!(Instant::from(Timecode::new(-1, 3)?).ticks(1_000), 0);
        Ok(())
    }

    #[test]
    fn clock_splits_the_ticks_into_hours_minutes_seconds_and_fraction() -> TestResult {
        // 3661,5 s = 1 h 1 min 1,5 s.
        let clock = Instant::from(Timecode::new(7_323, 2)?).clock(1_000);
        assert_eq!(
            (clock.hours, clock.minutes, clock.seconds, clock.fraction),
            (1, 1, 1, 500)
        );
        let clock = Instant::from(Timecode::new(360_000, 1)?).clock(100);
        assert_eq!(
            (clock.hours, clock.fraction),
            (100, 0),
            "les heures grandissent"
        );
        Ok(())
    }

    #[test]
    fn lerp_places_the_boundaries_exactly() -> TestResult {
        let start = Instant::from(Timecode::new(0, 1)?);
        let end = Instant::from(Timecode::new(1, 1)?);
        let ticks: Vec<_> = (0..=3)
            .map(|k| start.lerp(end, k, 3).ticks(1_000))
            .collect();
        assert_eq!(ticks, [0, 333, 667, 1_000]);
        Ok(())
    }
}
