//! Ce que deux intervalles ont en commun : chevauchement et intersection.
//!
//! Adjacents n'est pas chevauchés : `[0, 1)` et `[1, 2)` ne partagent aucun
//! instant et leur intersection est vide.

use std::cmp::{max, min};

use crate::error::Error;
use crate::range::TimeRange;

impl TimeRange {
    /// Les deux intervalles partagent au moins un instant.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end() && other.start < self.end()
    }

    /// Instants communs aux deux intervalles ; `None` s'il n'y en a aucun.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la durée de la partie commune sort de l'étendue
    /// de [`Timecode`](crate::Timecode) : deux bornes dans des bases premières
    /// entre elles peuvent donner un dénominateur qui dépasse `u32`.
    pub fn intersection(&self, other: &Self) -> Result<Option<Self>, Error> {
        let start = max(self.start, other.start);
        let end = min(self.end(), other.end());
        if start >= end {
            return Ok(None);
        }
        Self::between(start, end).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use crate::error::Operation;
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Error>;

    fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
        TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )
    }

    #[test]
    fn adjacent_ranges_do_not_overlap() -> TestResult {
        let first = range((0, 1), (1, 1))?;
        let second = range((1, 1), (1, 1))?;
        assert!(!first.overlaps(&second));
        assert!(!second.overlaps(&first));
        assert_eq!(first.intersection(&second)?, None);
        assert_eq!(second.intersection(&first)?, None);
        Ok(())
    }

    #[test]
    fn ranges_sharing_an_instant_overlap() -> TestResult {
        let first = range((0, 1), (1, 1))?;
        let second = range((999, 1_000), (1, 1))?;
        assert!(first.overlaps(&second));
        assert!(second.overlaps(&first));
        let inner = range((1, 4), (1, 4))?;
        assert!(first.overlaps(&inner));
        assert!(inner.overlaps(&first));
        Ok(())
    }

    #[test]
    fn intersection_is_the_common_part() -> TestResult {
        let first = range((0, 1), (1, 1))?;
        let second = range((1, 2), (1, 1))?;
        let common = range((1, 2), (1, 2))?;
        assert_eq!(first.intersection(&second)?, Some(common));
        assert_eq!(second.intersection(&first)?, Some(common));
        let inner = range((1, 4), (1, 4))?;
        assert_eq!(first.intersection(&inner)?, Some(inner));
        assert_eq!(inner.intersection(&inner)?, Some(inner));
        Ok(())
    }

    #[test]
    fn disjoint_ranges_have_no_intersection() -> TestResult {
        let first = range((0, 1), (1, 1))?;
        let second = range((2, 1), (1, 1))?;
        assert!(!first.overlaps(&second));
        assert_eq!(first.intersection(&second)?, None);
        Ok(())
    }

    #[test]
    fn a_common_part_whose_duration_leaves_the_type_is_an_overflow() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : la durée de la partie
        // commune, 1/65536 - 1/65537, a un dénominateur qui dépasse u32.
        let first = range((0, 1), (1, 65_536))?;
        let second = range((1, 65_537), (1, 1))?;
        assert!(first.overlaps(&second));
        assert_eq!(
            first.intersection(&second),
            Err(Error::Overflow {
                operation: Operation::Sub(Timecode::new(1, 65_536)?, Timecode::new(1, 65_537)?),
            })
        );
        Ok(())
    }

    // Une base par intervalle, ≤ 2^16 : la base commune de deux bornes tient
    // dans u32. Numérateurs dans i32 : portés à la base commune, ils restent
    // sous 2^49. Aucun débordement possible, donc chaque échec est une faute
    // de logique.
    fn any_range() -> impl Strategy<Value = TimeRange> {
        (1..=u32::from(u16::MAX), any::<i32>(), 1..=i32::MAX).prop_filter_map(
            "intervalle hors bornes",
            |(den, start, duration)| {
                let start = Timecode::new(i64::from(start), den).ok()?;
                let duration = Timecode::new(i64::from(duration), den).ok()?;
                TimeRange::new(start, duration).ok()
            },
        )
    }

    proptest! {
        #[test]
        fn intersection_lies_within_both_operands(a in any_range(), b in any_range()) {
            prop_assert!(a.start() < a.end());
            prop_assert!(b.start() < b.end());
            let common = a.intersection(&b)?;
            prop_assert_eq!(common, b.intersection(&a)?);
            prop_assert_eq!(common.is_some(), a.overlaps(&b));
            if let Some(common) = common {
                prop_assert!(common.start() < common.end());
                for whole in [a, b] {
                    prop_assert!(whole.contains(common.start()));
                    prop_assert!(whole.start() <= common.start());
                    prop_assert!(common.end() <= whole.end());
                }
            }
        }
    }
}
