//! Les horodatages de whisper, en centisecondes, vers le temps rationnel.
//!
//! whisper.cpp situe segments et tokens par deux entiers, `t0` et `t1`, en
//! centisecondes depuis le début de l'audio : `n` cs sont `n/100` s,
//! exactement, sans flottant (ADR 0003). Ce qu'il rend n'est pas pris tel
//! quel : un instant négatif n'est pas dans le fichier et revient à zéro ;
//! une fin qui ne suit pas le début — un token situé sur un seul pas, ce
//! que `token_timestamps` rend souvent pour une ponctuation — dure une
//! centiseconde, le pas du moteur, parce qu'un [`TimeRange`] vide n'existe
//! pas ; et un token que whisper place au-delà de la fin de son segment y
//! est ramené, parce qu'un mot est dit pendant son segment
//! ([`Segment::new`](crate::Segment::new)).

use svarog_timeline::{TimeRange, Timecode};

/// Centisecondes par seconde : la base de whisper.
const CENTI: u32 = 100;

/// `[start, end)` en centisecondes, `0 ≤ start < end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    start: i64,
    end: i64,
}

impl Span {
    /// L'intervalle que whisper dit par `t0` et `t1`, remis dans les bornes
    /// du type.
    pub(super) fn new(t0: i64, t1: i64) -> Self {
        // `i64::MAX - 1` : la centiseconde d'après doit encore tenir.
        let start = t0.clamp(0, i64::MAX - 1);
        Self {
            start,
            end: t1.max(start + 1),
        }
    }

    /// Le début, en centisecondes.
    pub(super) const fn start(self) -> i64 {
        self.start
    }

    /// La fin, en centisecondes.
    pub(super) const fn end(self) -> i64 {
        self.end
    }

    /// Du début de `self` à la fin de `last` : un mot fait de plusieurs
    /// tokens.
    pub(super) fn to(self, last: Self) -> Self {
        Self::new(self.start, last.end)
    }

    /// Le même intervalle ramené dans `outer` ; s'il en sort entièrement,
    /// la centiseconde de `outer` la plus proche.
    pub(super) fn within(self, outer: Self) -> Self {
        // `outer.end - 1 ≥ outer.start` et `start + 1 ≤ outer.end` : les
        // deux bornes de chaque `clamp` sont dans l'ordre.
        let start = self.start.clamp(outer.start, outer.end - 1);
        Self {
            start,
            end: self.end.clamp(start + 1, outer.end),
        }
    }

    /// En temps rationnel : `[start/100, end/100)` secondes.
    pub(super) fn range(self) -> TimeRange {
        let (Ok(start), Ok(duration)) = (
            Timecode::new(self.start, CENTI),
            Timecode::new(self.end - self.start, CENTI),
        ) else {
            unreachable!("le dénominateur est une constante non nulle")
        };
        let Ok(range) = TimeRange::new(start, duration) else {
            // `end > start` par construction : la durée est positive ; et
            // `start + duration` vaut `end/100`, qui tient dans un
            // `Timecode` puisque `end` est un `i64` et `100` un `u32`.
            unreachable!("un intervalle de centisecondes est un TimeRange")
        };
        range
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
        Ok(Timecode::new(num, den)?)
    }

    #[test]
    fn centiseconds_become_hundredths_of_a_second_exactly() -> TestResult {
        let range = Span::new(150, 275).range();
        assert_eq!(range.start(), seconds(3, 2)?);
        assert_eq!(range.end(), seconds(11, 4)?);
        assert_eq!(range.duration(), seconds(5, 4)?);
        Ok(())
    }

    #[test]
    fn zero_is_the_start_of_the_audio() -> TestResult {
        let range = Span::new(0, 100).range();
        assert_eq!(range.start(), Timecode::ZERO);
        assert_eq!(range.end(), seconds(1, 1)?);
        Ok(())
    }

    #[test]
    fn an_empty_or_reversed_span_lasts_one_centisecond() -> TestResult {
        for (t0, t1) in [(0, 0), (42, 42), (42, 10)] {
            let range = Span::new(t0, t1).range();
            assert_eq!(range.duration(), seconds(1, 100)?, "[{t0}, {t1})");
        }
        Ok(())
    }

    #[test]
    fn a_negative_instant_is_brought_back_to_zero() -> TestResult {
        let range = Span::new(-5, 20).range();
        assert_eq!(range.start(), Timecode::ZERO);
        assert_eq!(range.end(), seconds(1, 5)?);
        assert_eq!(Span::new(-30, -10), Span::new(0, 1));
        Ok(())
    }

    #[test]
    fn the_largest_instants_still_convert() -> TestResult {
        let range = Span::new(i64::MAX, i64::MAX).range();
        assert_eq!(range.end(), seconds(i64::MAX, 100)?);
        assert_eq!(range.start(), seconds(i64::MAX - 1, 100)?);
        let whole = Span::new(0, i64::MAX).range();
        assert_eq!(whole.duration(), seconds(i64::MAX, 100)?);
        Ok(())
    }

    #[test]
    fn a_token_past_its_segment_is_brought_back_inside() {
        let segment = Span::new(100, 200);
        assert_eq!(Span::new(180, 230).within(segment), Span::new(180, 200));
        assert_eq!(Span::new(90, 120).within(segment), Span::new(100, 120));
        assert_eq!(Span::new(120, 150).within(segment), Span::new(120, 150));
    }

    #[test]
    fn a_token_wholly_outside_its_segment_keeps_the_nearest_centisecond() {
        let segment = Span::new(100, 200);
        assert_eq!(Span::new(250, 300).within(segment), Span::new(199, 200));
        assert_eq!(Span::new(10, 20).within(segment), Span::new(100, 101));
    }

    #[test]
    fn a_word_runs_from_its_first_token_to_its_last() {
        assert_eq!(Span::new(10, 20).to(Span::new(25, 40)), Span::new(10, 40));
    }
}
