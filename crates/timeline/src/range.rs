//! Intervalle de temps semi-ouvert : `start` inclus, `end` exclu.
//!
//! Semi-ouvert pour que deux intervalles adjacents — l'un finit où l'autre
//! commence — ne partagent aucun instant : c'est ce qui permet de paver une
//! piste sans chevauchement (docs/INGENIERIE.md § 3.5).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::timecode::Timecode;

/// Intervalle `[start, end)` : `start` en fait partie, `end = start + duration`
/// n'en fait pas partie.
///
/// La durée est strictement positive : un intervalle contient toujours au
/// moins l'instant `start`. `Debug` donne `[start, end)` en fractions ;
/// sérialisé, ce sont `start` et `duration` (`serialize.rs`).
///
/// ```
/// use svarog_timeline::{Error, TimeRange, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let first = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?;
/// let second = TimeRange::new(first.end(), Timecode::new(3, 1)?)?;
/// // Adjacents : la fin de l'un est le début de l'autre, sans instant commun.
/// assert!(!first.overlaps(&second));
/// assert!(first.contains(first.start()) && !first.contains(first.end()));
/// let whole = first.union_if_adjacent(&second)?;
/// assert_eq!(whole.map(|range| range.end()), Some(Timecode::new(5, 1)?));
/// // Un intervalle vide ne se construit pas.
/// let empty = TimeRange::new(first.start(), Timecode::new(0, 1)?);
/// assert!(matches!(empty, Err(Error::EmptyRange { .. })));
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    try_from = "crate::serialize::Bounds",
    into = "crate::serialize::Bounds"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TimeRange {
    pub(crate) start: Timecode,
    pub(crate) duration: Timecode,
}

impl TimeRange {
    /// Construit `[start, start + duration)`.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyRange`] si `duration ≤ 0` ; [`Error::Overflow`] si
    /// `start + duration` sort de l'étendue de [`Timecode`].
    pub fn new(start: Timecode, duration: Timecode) -> Result<Self, Error> {
        if duration.num() <= 0 {
            return Err(Error::EmptyRange { duration });
        }
        // La somme n'est pas gardée, seulement la preuve qu'elle tient :
        // `end()` la recalcule sans pouvoir déborder.
        start.checked_add(duration)?;
        Ok(Self { start, duration })
    }

    /// `[start, end)` par ses deux bornes.
    pub(crate) fn between(start: Timecode, end: Timecode) -> Result<Self, Error> {
        let duration = end.checked_sub(start)?;
        Self::new(start, duration)
    }

    /// Premier instant de l'intervalle, inclus.
    #[must_use]
    pub const fn start(&self) -> Timecode {
        self.start
    }

    /// Longueur de l'intervalle, strictement positive.
    #[must_use]
    pub const fn duration(&self) -> Timecode {
        self.duration
    }

    /// Borne de fin, exclue : `start + duration`.
    #[must_use]
    pub fn end(&self) -> Timecode {
        let Ok(end) = self.start.checked_add(self.duration) else {
            // `new` a calculé cette même somme et refusé l'intervalle si elle
            // débordait ; les deux opérandes n'ont pas changé depuis.
            unreachable!("la borne de fin a été vérifiée à la construction")
        };
        end
    }

    /// `start ≤ at < end`.
    #[must_use]
    pub fn contains(&self, at: Timecode) -> bool {
        self.start <= at && at < self.end()
    }
}

impl fmt::Debug for TimeRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:?}, {:?})", self.start, self.end())
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Operation;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn new_refuses_a_zero_duration() -> TestResult {
        let zero = Timecode::new(0, 48_000)?;
        let error = TimeRange::new(Timecode::new(1, 25)?, zero);
        assert_eq!(error, Err(Error::EmptyRange { duration: zero }));
        assert_eq!(
            error.map_err(|error| error.to_string()),
            Err("intervalle vide : durée 0/1 s".to_owned())
        );
        Ok(())
    }

    #[test]
    fn new_refuses_a_negative_duration() -> TestResult {
        let backwards = Timecode::new(-1, 25)?;
        assert_eq!(
            TimeRange::new(Timecode::new(1, 1)?, backwards),
            Err(Error::EmptyRange {
                duration: backwards
            })
        );
        Ok(())
    }

    #[test]
    fn new_refuses_an_end_beyond_i64() -> TestResult {
        let widest = Timecode::new(i64::MAX, 1)?;
        let one = Timecode::new(1, 1)?;
        assert_eq!(
            TimeRange::new(widest, one),
            Err(Error::Overflow {
                operation: Operation::Add(widest, one),
            })
        );
        Ok(())
    }

    #[test]
    fn end_is_start_plus_duration_in_the_common_base() -> TestResult {
        let range = TimeRange::new(Timecode::new(1, 30)?, Timecode::new(1, 48_000)?)?;
        assert_eq!(range.end(), Timecode::new(1_601, 48_000)?);
        assert_eq!(range.start(), Timecode::new(1, 30)?);
        assert_eq!(range.duration(), Timecode::new(1, 48_000)?);
        Ok(())
    }

    #[test]
    fn contains_the_start_but_not_the_end() -> TestResult {
        let range = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(1, 1)?)?;
        assert!(range.contains(Timecode::new(1, 2)?));
        assert!(range.contains(Timecode::new(1, 1)?));
        assert!(range.contains(Timecode::new(1_499, 1_000)?));
        assert!(!range.contains(Timecode::new(3, 2)?));
        assert!(!range.contains(Timecode::new(0, 1)?));
        Ok(())
    }

    #[test]
    fn debug_shows_the_half_open_bounds() -> TestResult {
        let range = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(1, 1)?)?;
        assert_eq!(format!("{range:?}"), "[1/2, 3/2)");
        Ok(())
    }
}
