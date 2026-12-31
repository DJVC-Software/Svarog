//! Où l'on regarde : le dixième de la durée pour la vignette, les milieux
//! de `count` intervalles égaux pour la bande. Du temps rationnel, exact
//! (docs/INGENIERIE.md § 2.3) ; ce qui déborde est rendu, jamais arrondi.

use std::num::NonZeroU8;

use svarog_timeline::{Ratio, Timecode};

/// Le dixième de `duration` : l'instant de la vignette.
pub(super) fn tenth(duration: Timecode) -> Result<Timecode, svarog_timeline::Error> {
    duration.checked_mul_ratio(Ratio::new(1, 10)?)
}

/// Les milieux de `count` intervalles égaux de `duration` — `(2k + 1) /
/// 2·count` de la durée, `k` de `0` à `count − 1` — : les instants de la
/// bande, dans l'ordre.
pub(super) fn midpoints(
    duration: Timecode,
    count: NonZeroU8,
) -> Result<Vec<Timecode>, svarog_timeline::Error> {
    (0..count.get())
        .map(|k| {
            let share = Ratio::new(i64::from(k) * 2 + 1, u32::from(count.get()) * 2)?;
            duration.checked_mul_ratio(share)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Error;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn count(n: u8) -> Result<NonZeroU8, String> {
        NonZeroU8::new(n).ok_or_else(|| "compte nul".to_owned())
    }

    fn seconds(num: i64, den: u32) -> Result<Timecode, Error> {
        Timecode::new(num, den)
    }

    #[test]
    fn the_thumbnail_instant_is_a_tenth_of_the_duration() -> TestResult {
        assert_eq!(tenth(seconds(10, 1)?)?, seconds(1, 1)?);
        assert_eq!(tenth(seconds(5, 1)?)?, seconds(1, 2)?);
        // 1001/24000 s × 1/10 : exact, jamais arrondi.
        assert_eq!(tenth(seconds(1_001, 24_000)?)?, seconds(1_001, 240_000)?);
        Ok(())
    }

    #[test]
    fn the_strip_instants_are_the_midpoints_of_equal_intervals() -> TestResult {
        let four = midpoints(seconds(10, 1)?, count(4)?)?;
        assert_eq!(
            four,
            [
                seconds(5, 4)?,
                seconds(15, 4)?,
                seconds(25, 4)?,
                seconds(35, 4)?
            ]
        );
        assert_eq!(midpoints(seconds(10, 1)?, count(1)?)?, [seconds(5, 1)?]);
        Ok(())
    }
}
