//! Formes lisibles, calculées en entiers : `HH:MM:SS.mmm` et `HH:MM:SS:FF`.
//!
//! Les deux tronquent vers zéro et gardent le signe : `-1/3` s donne
//! `-00:00:00.333`. Les heures s'écrivent sur deux chiffres au moins et
//! grandissent au besoin.

use std::fmt;

use crate::frame_rate::FrameRate;
use crate::timecode::Timecode;

/// `HH:MM:SS:FF` d'un instant à une cadence, rendu par [`Timecode::frame_display`].
#[derive(Debug, Clone, Copy)]
pub struct FrameDisplay {
    time: Timecode,
    rate: FrameRate,
}

impl Timecode {
    /// Compteur de trames non drop-frame (SMPTE 12M) à la cadence `rate`.
    ///
    /// Le compteur avance d'une seconde toutes les `ceil(rate)` trames : 30 à
    /// 30000/1001 i/s. À cette cadence, il prend donc 3,6 s de retard par
    /// heure sur l'horloge murale ; le drop-frame, qui saute des numéros pour
    /// rattraper ce retard, n'est pas pris en charge. [`Display`](fmt::Display)
    /// sur le `Timecode` lui-même donne l'heure murale exacte à la milliseconde.
    #[must_use]
    pub const fn frame_display(self, rate: FrameRate) -> FrameDisplay {
        FrameDisplay { time: self, rate }
    }
}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let milliseconds = u128::from(self.num.unsigned_abs()) * 1_000 / u128::from(self.den.get());
        let (hours, minutes, seconds) = clock(milliseconds / 1_000);
        let sign = sign(self.num);
        write!(
            f,
            "{sign}{hours:02}:{minutes:02}:{seconds:02}.{:03}",
            milliseconds % 1_000
        )
    }
}

impl fmt::Display for FrameDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (rate_num, rate_den) = (
            u128::from(self.rate.num().get()),
            u128::from(self.rate.den().get()),
        );
        let frames = u128::from(self.time.num.unsigned_abs()) * rate_num
            / (u128::from(self.time.den.get()) * rate_den);
        let per_second = rate_num.div_ceil(rate_den);
        let (hours, minutes, seconds) = clock(frames / per_second);
        let sign = sign(self.time.num);
        write!(
            f,
            "{sign}{hours:02}:{minutes:02}:{seconds:02}:{:02}",
            frames % per_second
        )
    }
}

fn clock(seconds: u128) -> (u128, u128, u128) {
    (seconds / 3_600, seconds / 60 % 60, seconds % 60)
}

fn sign(num: i64) -> &'static str {
    if num < 0 { "-" } else { "" }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn display_is_hours_minutes_seconds_milliseconds() -> TestResult {
        // 3661,5 s = 1 h 1 min 1,5 s.
        assert_eq!(Timecode::new(7_323, 2)?.to_string(), "01:01:01.500");
        assert_eq!(Timecode::new(0, 1)?.to_string(), "00:00:00.000");
        Ok(())
    }

    #[test]
    fn display_truncates_the_milliseconds() -> TestResult {
        assert_eq!(Timecode::new(1, 3)?.to_string(), "00:00:00.333");
        assert_eq!(Timecode::new(2, 3)?.to_string(), "00:00:00.666");
        assert_eq!(Timecode::new(2_999, 1_000)?.to_string(), "00:00:02.999");
        Ok(())
    }

    #[test]
    fn display_keeps_the_sign_and_grows_past_99_hours() -> TestResult {
        assert_eq!(Timecode::new(-1, 3)?.to_string(), "-00:00:00.333");
        assert_eq!(Timecode::new(360_000, 1)?.to_string(), "100:00:00.000");
        Ok(())
    }

    #[test]
    fn frame_display_counts_frames_at_the_rate() -> TestResult {
        let half = Timecode::new(1, 2)?;
        assert_eq!(
            half.frame_display(FrameRate::FPS_25).to_string(),
            "00:00:00:12"
        );
        assert_eq!(
            half.frame_display(FrameRate::FPS_60).to_string(),
            "00:00:00:30"
        );
        let one_frame_short = Timecode::new(23, 24)?;
        assert_eq!(
            one_frame_short.frame_display(FrameRate::FPS_24).to_string(),
            "00:00:00:23"
        );
        assert_eq!(
            Timecode::new(-3_661, 1)?
                .frame_display(FrameRate::FPS_24)
                .to_string(),
            "-01:01:01:00"
        );
        Ok(())
    }

    #[test]
    fn frame_display_is_non_drop_frame_at_a_fractional_rate() -> TestResult {
        // Une heure murale à 30000/1001 i/s : 107 892 trames entières, comptées
        // 30 par seconde. Le compteur affiche 59 min 56 s et 12 trames.
        let one_hour = Timecode::new(3_600, 1)?;
        assert_eq!(
            one_hour.frame_display(FrameRate::FPS_29_97).to_string(),
            "00:59:56:12"
        );
        // La trame 30 est bien la seconde 1 du compteur, pas la seconde 1,001.
        let frame_30 = Timecode::from_frames(30, FrameRate::FPS_29_97)?;
        assert_eq!(
            frame_30.frame_display(FrameRate::FPS_29_97).to_string(),
            "00:00:01:00"
        );
        assert_eq!(frame_30.to_string(), "00:00:01.001");
        Ok(())
    }
}
