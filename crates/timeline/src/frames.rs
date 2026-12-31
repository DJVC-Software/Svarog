//! Conversion entre instants et numéros de trame, à une cadence donnée.

use crate::error::{Error, GridError, Operation};
use crate::frame_rate::FrameRate;
use crate::timecode::Timecode;

impl Timecode {
    /// Instant de la trame `frame` à la cadence `rate` : `frame × den / num`.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'instant réduit sort de `i64`.
    pub fn from_frames(frame: i64, rate: FrameRate) -> Result<Self, Error> {
        let num = i128::from(frame) * i128::from(rate.den().get());
        Self::fit(num, i128::from(rate.num().get())).ok_or(Error::Overflow {
            operation: Operation::FromFrames(frame, rate),
        })
    }

    /// Numéro de la trame qui commence à cet instant, à la cadence `rate`.
    ///
    /// # Errors
    ///
    /// [`GridError::Precision`] si l'instant n'est pas une frontière de trame ;
    /// [`Error::Overflow`] si le numéro sort de `i64`.
    pub fn frames_at(self, rate: FrameRate) -> Result<i64, Error> {
        let scaled = i128::from(self.num) * i128::from(rate.num().get());
        let divisor = i128::from(self.den.get()) * i128::from(rate.den().get());
        if scaled % divisor != 0 {
            return Err(GridError::Precision {
                value: self,
                unit: Self::reduced(i64::from(rate.den().get()), rate.num()),
            }
            .into());
        }
        i64::try_from(scaled / divisor).map_err(|_| Error::Overflow {
            operation: Operation::FramesAt(self, rate),
        })
    }

    /// Numéro de la trame qui **contient** cet instant, à la cadence
    /// `rate` : la dernière dont le début ne dépasse pas l'instant.
    ///
    /// Là où [`frames_at`](Self::frames_at) refuse un instant hors
    /// grille, celle-ci le ramène toujours à une trame — la précédente.
    /// C'est ce qu'un refus a besoin de nommer pour être réparable :
    /// « votre début n'est pas sur une trame » sans dire laquelle
    /// n'apprend rien à qui ne connaît pas la cadence.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si le numéro sort de `i64`.
    pub fn frame_containing(self, rate: FrameRate) -> Result<i64, Error> {
        let scaled = i128::from(self.num) * i128::from(rate.num().get());
        let divisor = i128::from(self.den.get()) * i128::from(rate.den().get());
        // Le diviseur est positif, et `div_euclid` arrondit vers le bas
        // des deux côtés de zéro là où `/` tronque vers zéro : sans lui,
        // −1/50 s « contiendrait » la trame 0, qui commence après.
        i64::try_from(scaled.div_euclid(divisor)).map_err(|_| Error::Overflow {
            operation: Operation::FramesAt(self, rate),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::error::GridError;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn from_frames_then_frames_at_round_trips_at_a_fractional_rate() -> TestResult {
        let thirtieth = Timecode::from_frames(30, FrameRate::FPS_29_97)?;
        assert_eq!(thirtieth, Timecode::new(1_001, 1_000)?);
        assert_eq!(thirtieth.frames_at(FrameRate::FPS_29_97)?, 30);
        Ok(())
    }

    #[test]
    fn a_negative_instant_counts_negative_frames() -> TestResult {
        assert_eq!(Timecode::new(-1, 25)?.frames_at(FrameRate::FPS_25)?, -1);
        assert_eq!(
            Timecode::from_frames(-3, FrameRate::FPS_25)?,
            Timecode::new(-3, 25)?
        );
        Ok(())
    }

    #[test]
    fn an_instant_off_a_frame_boundary_is_a_precision_error_naming_the_frame() -> TestResult {
        let sample = Timecode::new(1, 48_000)?;
        assert_eq!(
            sample.frames_at(FrameRate::FPS_23_976),
            Err(GridError::Precision {
                value: sample,
                unit: Timecode::new(1_001, 24_000)?,
            }
            .into())
        );
        Ok(())
    }

    #[test]
    fn the_frame_containing_an_instant_is_the_one_before_it() -> TestResult {
        // 2 s à 29,97 i/s : entre la trame 59, à 59059/30000 s, et la 60,
        // à 1001/500 s. Aucune seconde ronde n'est sur cette grille.
        let two = Timecode::new(2, 1)?;
        assert_eq!(two.frame_containing(FrameRate::FPS_29_97)?, 59);
        assert_eq!(
            Timecode::from_frames(59, FrameRate::FPS_29_97)?,
            Timecode::new(59_059, 30_000)?
        );
        // Sur la grille, c'est la trame elle-même : 2 s à 25 i/s.
        assert_eq!(two.frame_containing(FrameRate::FPS_25)?, 50);
        assert_eq!(two.frames_at(FrameRate::FPS_25)?, 50);
        Ok(())
    }

    #[test]
    fn a_negative_instant_falls_in_the_frame_that_started_before_it() -> TestResult {
        // −1/50 s est au milieu de la trame −1, qui commence à −1/25 s.
        // Une troncature vers zéro rendrait 0, dont la trame commence
        // *après* l'instant.
        let half_a_frame_before = Timecode::new(-1, 50)?;
        assert_eq!(half_a_frame_before.frame_containing(FrameRate::FPS_25)?, -1);
        Ok(())
    }

    #[test]
    fn frames_beyond_i64_are_an_overflow() -> TestResult {
        let widest = Timecode::new(i64::MAX, 1)?;
        assert_eq!(
            widest.frames_at(FrameRate::FPS_25),
            Err(Error::Overflow {
                operation: Operation::FramesAt(widest, FrameRate::FPS_25),
            })
        );
        // 1001 et 24000 sont premiers entre eux : rien ne se réduit.
        assert_eq!(
            Timecode::from_frames(i64::MAX, FrameRate::FPS_23_976),
            Err(Error::Overflow {
                operation: Operation::FromFrames(i64::MAX, FrameRate::FPS_23_976),
            })
        );
        assert_eq!(
            widest.frame_containing(FrameRate::FPS_25),
            Err(Error::Overflow {
                operation: Operation::FramesAt(widest, FrameRate::FPS_25),
            })
        );
        Ok(())
    }
}
