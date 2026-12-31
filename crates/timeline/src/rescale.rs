//! Changement de base : exact ou refusé, arrondi seulement sous son nom.
//!
//! Le résultat n'est pas réduit : il porte la base demandée, et
//! [`Timecode::num`] y est le nombre de ticks (le `pts` d'une `time_base`
//! ffmpeg, la position sur la grille d'une timeline).

use std::num::NonZeroU32;

use crate::error::{Error, GridError, Operation};
use crate::timecode::Timecode;

impl Timecode {
    /// Porte la valeur dans la base `1/den`, sans changer de valeur.
    ///
    /// # Errors
    ///
    /// [`GridError::Precision`] si la valeur n'est pas un multiple de `1/den` ;
    /// [`Error::Overflow`] si le nombre de ticks sort de `i64`.
    pub fn rescale(self, den: NonZeroU32) -> Result<Self, Error> {
        let (scaled, divisor) = self.scaled(den);
        if scaled % divisor != 0 {
            return Err(GridError::Precision {
                value: self,
                unit: Self::reduced(1, den),
            }
            .into());
        }
        self.in_base(scaled / divisor, den)
    }

    /// Porte la valeur dans la base `1/den`, au tick le plus proche.
    ///
    /// À égale distance de deux ticks, l'arrondi s'éloigne de zéro
    /// (`AV_ROUND_NEAR_INF` de ffmpeg) : `1/50` s vaut `1/25` s à 25 i/s,
    /// `-1/50` s vaut `-1/25` s. C'est le seul endroit du domaine où une
    /// précision se perd, et l'appelant l'a demandé par le nom.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si le nombre de ticks sort de `i64`.
    pub fn rescale_round(self, den: NonZeroU32) -> Result<Self, Error> {
        let (scaled, divisor) = self.scaled(den);
        let half = divisor / 2;
        let rounded = if scaled >= 0 {
            (scaled + half) / divisor
        } else {
            -((half - scaled) / divisor)
        };
        self.in_base(rounded, den)
    }

    /// `(num × den, self.den)` : les ticks valent le quotient des deux.
    fn scaled(self, den: NonZeroU32) -> (i128, i128) {
        (
            i128::from(self.num) * i128::from(den.get()),
            i128::from(self.den.get()),
        )
    }

    fn in_base(self, ticks: i128, den: NonZeroU32) -> Result<Self, Error> {
        let num = i64::try_from(ticks).map_err(|_| Error::Overflow {
            operation: Operation::Rescale(self, den),
        })?;
        Ok(Self { num, den })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn rescale_keeps_the_value_and_takes_the_base() -> TestResult {
        let frame = Timecode::new(1, 30)?;
        let scaled = frame.rescale(NonZeroU32::try_from(48_000)?)?;
        assert_eq!((scaled.num(), scaled.den().get()), (1_600, 48_000));
        assert_eq!(scaled, frame);
        Ok(())
    }

    #[test]
    fn rescale_to_an_incompatible_base_is_a_precision_error() -> TestResult {
        let sample = Timecode::new(1, 48_000)?;
        let error = sample.rescale(NonZeroU32::try_from(30)?);
        assert_eq!(
            error,
            Err(GridError::Precision {
                value: sample,
                unit: Timecode::new(1, 30)?,
            }
            .into())
        );
        assert_eq!(
            error.map_err(|error| error.to_string()),
            Err("1/48000 s n'est pas un multiple de 1/30 s".to_owned())
        );
        Ok(())
    }

    #[test]
    fn rescale_round_takes_the_nearest_tick() -> TestResult {
        let base = NonZeroU32::try_from(25)?;
        // 1/7 s = 3,57 trames ; 2/7 s = 7,14 trames.
        assert_eq!(Timecode::new(1, 7)?.rescale_round(base)?.num(), 4);
        assert_eq!(Timecode::new(2, 7)?.rescale_round(base)?.num(), 7);
        assert_eq!(Timecode::new(-1, 7)?.rescale_round(base)?.num(), -4);
        assert_eq!(Timecode::new(-2, 7)?.rescale_round(base)?.num(), -7);
        Ok(())
    }

    #[test]
    fn rescale_round_breaks_ties_away_from_zero() -> TestResult {
        let base = NonZeroU32::try_from(25)?;
        assert_eq!(Timecode::new(1, 50)?.rescale_round(base)?.num(), 1);
        assert_eq!(Timecode::new(-1, 50)?.rescale_round(base)?.num(), -1);
        assert_eq!(Timecode::new(3, 50)?.rescale_round(base)?.num(), 2);
        Ok(())
    }

    #[test]
    fn rescale_round_is_exact_on_the_grid() -> TestResult {
        let frame = Timecode::new(1, 30)?;
        let rounded = frame.rescale_round(NonZeroU32::try_from(48_000)?)?;
        assert_eq!((rounded.num(), rounded.den().get()), (1_600, 48_000));
        Ok(())
    }

    #[test]
    fn ticks_beyond_i64_are_an_overflow() -> TestResult {
        let widest = Timecode::new(i64::MAX, 1)?;
        let base = NonZeroU32::try_from(2)?;
        let expected = Err(Error::Overflow {
            operation: Operation::Rescale(widest, base),
        });
        assert_eq!(widest.rescale(base), expected);
        assert_eq!(widest.rescale_round(base), expected);
        Ok(())
    }
}
