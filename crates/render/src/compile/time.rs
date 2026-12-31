//! Le temps tel que ffmpeg le lit dans une option de filtre : une durée
//! ou un instant en secondes décimales, une cadence en fraction.
//!
//! Les options `duration` (`trim=start=`, `trim=end=`, `color=d=`,
//! `anullsrc=d=`) passent par `av_parse_time` : `[-]S+[.m...]`, la
//! partie décimale tronquée à la microseconde, et jamais une fraction —
//! `1/3` est refusé, vérifié sur ffmpeg 9. Un [`Timecode`] est un
//! rationnel exact (ADR 0003) ; ce qui s'écrit est sa valeur arrondie à
//! la microseconde la plus proche ([`Timecode::rescale_round`]), avec
//! autant de décimales qu'il en faut et pas une de plus : `2`, `0.5`,
//! `0.333333`. Exact dès que la base divise un million — les secondes
//! entières, les bases 1 000 et 1 000 000 ; sur une base de 48 kHz,
//! `1/48000` s s'écrit `0.000021`, à 0,2 µs de sa valeur, quand une
//! trame en dure 40 000. Jamais plus de six décimales : ffmpeg lit
//! exactement ce qui est écrit, il n'a rien à tronquer.
//!
//! Les options `video_rate` (`fps=fps=`, `color=r=`) lisent une fraction
//! telle quelle : la cadence s'écrit `num/den`, exacte, `30000/1001`
//! comme `25/1`.

use std::num::NonZeroU32;

use svarog_timeline::{FrameRate, Timecode};

use crate::domain::Error;

/// La base de ce que `av_parse_time` garde.
pub(super) const MICROS_PER_SECOND: NonZeroU32 = match NonZeroU32::new(1_000_000) {
    Some(den) => den,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// `time` en secondes décimales, à la microseconde la plus proche.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si le nombre de microsecondes sort de `i64` :
/// au-delà de 292 000 ans.
pub(super) fn seconds(time: Timecode) -> Result<String, Error> {
    let micros = time
        .rescale_round(MICROS_PER_SECOND)
        .map_err(super::overflow)?
        .num();
    let sign = if micros < 0 { "-" } else { "" };
    let magnitude = micros.unsigned_abs();
    let whole = magnitude / u64::from(MICROS_PER_SECOND.get());
    let fraction = magnitude % u64::from(MICROS_PER_SECOND.get());
    if fraction == 0 {
        return Ok(format!("{sign}{whole}"));
    }
    let digits = format!("{fraction:06}");
    Ok(format!("{sign}{whole}.{}", digits.trim_end_matches('0')))
}

/// `rate` en fraction `num/den`.
pub(super) fn rate(rate: FrameRate) -> String {
    format!("{}/{}", rate.num(), rate.den())
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn written(num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
        Ok(seconds(Timecode::new(num, den)?)?)
    }

    #[test]
    fn whole_seconds_are_written_without_a_decimal_point() -> TestResult {
        assert_eq!(written(0, 1)?, "0");
        assert_eq!(written(2, 1)?, "2");
        assert_eq!(written(96_000, 48_000)?, "2");
        Ok(())
    }

    #[test]
    fn a_finite_decimal_is_written_exactly_with_no_trailing_zero() -> TestResult {
        assert_eq!(written(1, 2)?, "0.5");
        assert_eq!(written(1, 25)?, "0.04");
        assert_eq!(written(3, 8)?, "0.375");
        assert_eq!(written(1, 1_000_000)?, "0.000001");
        assert_eq!(written(2_500_001, 1_000_000)?, "2.500001");
        Ok(())
    }

    #[test]
    fn an_infinite_decimal_is_rounded_to_the_nearest_microsecond() -> TestResult {
        assert_eq!(written(1, 3)?, "0.333333");
        assert_eq!(written(2, 3)?, "0.666667");
        assert_eq!(written(1, 48_000)?, "0.000021", "20,83 µs");
        assert_eq!(written(1_001, 30_000)?, "0.033367", "33,3666… ms");
        Ok(())
    }

    #[test]
    fn a_negative_time_keeps_its_sign_in_front_of_the_digits() -> TestResult {
        assert_eq!(written(-1, 2)?, "-0.5");
        assert_eq!(written(-3, 1)?, "-3");
        Ok(())
    }

    #[test]
    fn a_time_beyond_the_microsecond_range_is_an_overflow() -> TestResult {
        let refused = seconds(Timecode::new(i64::MAX, 1)?);
        assert!(
            matches!(refused, Err(Error::TimeOverflow { .. })),
            "{refused:?}"
        );
        Ok(())
    }

    #[test]
    fn a_rate_is_written_as_its_reduced_fraction() -> TestResult {
        assert_eq!(rate(FrameRate::FPS_25), "25/1");
        assert_eq!(rate(FrameRate::FPS_29_97), "30000/1001");
        assert_eq!(rate(FrameRate::new(50, 2)?), "25/1");
        Ok(())
    }
}
