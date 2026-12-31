//! L'horodatage d'un bloc SRT : `HH:MM:SS,mmm --> HH:MM:SS,mmm` en
//! intervalle rationnel.
//!
//! Le point est admis à la place de la virgule, comme ffmpeg le fait ; le
//! reste est strict — deux chiffres de minutes, deux de secondes, trois de
//! millisecondes —, parce qu'un horodatage deviné se voit au rendu, trop
//! tard. Le résultat est un [`TimeRange`] de base 1 000 : des
//! millisecondes exactes, jamais un flottant (ADR 0003).

use svarog_timeline::{TimeRange, Timecode};

use crate::domain::error::Error;

use super::{SrtDefect, defect};

/// L'intervalle que `timing` décrit, à la ligne `at`.
///
/// # Errors
///
/// [`Error::Srt`] portant [`SrtDefect::Timing`] si la flèche ou l'un des
/// deux instants ne se lit pas, [`SrtDefect::Range`] si la fin n'est pas
/// après le début.
pub(super) fn interval(at: usize, timing: &str) -> Result<TimeRange, Error> {
    let Some((start, end)) = timing.split_once("-->") else {
        return Err(defect(at, SrtDefect::Timing));
    };
    let (start, end) = (instant(at, start)?, instant(at, end)?);
    // Les deux refus de `timeline` disent ici la même chose du fichier :
    // la paire d'horodatages n'est pas un intervalle. L'erreur elle-même
    // ne se porte pas, `Error` n'a pas de destructeur (`error.rs`).
    let duration = end
        .checked_sub(start)
        .map_err(|_| defect(at, SrtDefect::Range))?;
    TimeRange::new(start, duration).map_err(|_| defect(at, SrtDefect::Range))
}

/// `HH:MM:SS,mmm` en millisecondes exactes, à la ligne `at`.
fn instant(at: usize, text: &str) -> Result<Timecode, Error> {
    let text = text.trim();
    let refusal = || defect(at, SrtDefect::Timing);
    let (clock, millis) = text
        .split_once(',')
        .or_else(|| text.split_once('.'))
        .ok_or_else(refusal)?;
    let mut fields = clock.split(':');
    let (Some(hours), Some(minutes), Some(seconds), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(refusal());
    };
    let (Some(hours), Some(minutes), Some(seconds), Some(millis)) = (
        digits(hours, 1, 4),
        digits(minutes, 2, 2),
        digits(seconds, 2, 2),
        digits(millis, 3, 3),
    ) else {
        return Err(refusal());
    };
    // Quatre chiffres d'heures au plus : le total tient sous 3,6 × 10¹⁰
    // millisecondes, loin de l'étendue de `i64`, et aucun calcul ne peut
    // déborder.
    let total = ((hours * 60 + minutes) * 60 + seconds) * 1_000 + millis;
    Timecode::new(total, 1_000).map_err(|_| refusal())
}

/// `text` en entier, s'il compte de `min` à `max` chiffres et rien
/// d'autre : `parse` accepterait `+1`, `-0` et les chiffres arabes de
/// toutes les écritures.
fn digits(text: &str, min: usize, max: usize) -> Option<i64> {
    let count = text.len();
    if count < min || count > max || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// L'intervalle lu à la ligne 2, ou le refus.
    fn read(timing: &str) -> String {
        interval(1, timing).map_or_else(|error| error.to_string(), |range| format!("{range:?}"))
    }

    #[test]
    fn an_arrow_between_two_timestamps_gives_the_interval() {
        assert_eq!(read("00:00:01,000 --> 00:00:02,500"), "[1/1, 5/2)");
        assert_eq!(read("00:01:00,250 --> 01:00:00,000"), "[241/4, 3600/1)");
        assert_eq!(
            read("  00:00:01,000   -->   00:00:02,000  "),
            "[1/1, 2/1)",
            "les blancs autour des instants ne comptent pas"
        );
    }

    #[test]
    fn a_timestamp_is_read_as_exact_milliseconds() -> TestResult {
        let range = interval(1, "00:00:00,001 --> 00:00:00,334")?;
        assert_eq!(range.start(), Timecode::new(1, 1_000)?);
        assert_eq!(range.end(), Timecode::new(334, 1_000)?);
        Ok(())
    }

    #[test]
    fn the_largest_readable_timestamp_is_four_digits_of_hours() {
        assert_eq!(
            read("0000:00:00,000 --> 9999:59:59,999"),
            "[0/1, 35999999999/1000)"
        );
    }

    #[test]
    fn a_dot_is_read_in_place_of_the_comma() {
        assert_eq!(
            read("00:00:01.000 --> 00:00:02.500"),
            read("00:00:01,000 --> 00:00:02,500")
        );
    }

    #[test]
    fn a_timing_that_does_not_read_is_refused_at_its_line() {
        for timing in [
            "",
            "00:00:01,000",
            "00:00:01,000 -> 00:00:02,000",
            "00:00:1,000 --> 00:00:02,000",
            "00:00:01,00 --> 00:00:02,000",
            "00000:00:01,000 --> 00:00:02,000",
            "00:00:01,000 --> 00:00:02,000 --> 00:00:03,000",
            "00:00:+1,000 --> 00:00:02,000",
        ] {
            assert_eq!(
                read(timing),
                "sous-titres : ligne 2 : horodatage HH:MM:SS,mmm --> HH:MM:SS,mmm attendu",
                "{timing:?}"
            );
        }
    }

    #[test]
    fn an_end_at_or_before_the_start_is_refused() {
        for timing in [
            "00:00:02,000 --> 00:00:02,000",
            "00:00:02,000 --> 00:00:01,999",
        ] {
            assert_eq!(
                read(timing),
                "sous-titres : ligne 2 : intervalle vide : la fin n'est pas après le début",
                "{timing:?}"
            );
        }
    }
}
