//! Le temps OTIO — `RationalTime.1`, `TimeRange.1` — exact depuis
//! [`Timecode`].
//!
//! OTIO écrit un instant en `value / rate` secondes, deux nombres JSON que
//! sa bibliothèque lit en `double`. Un entier s'y écrit et s'y relit sans
//! perte jusqu'à 2⁵³ ; c'est donc des entiers que l'export écrit, et aucun
//! `f64` n'entre dans le calcul (docs/INGENIERIE.md § 2.3) :
//!
//! - sur la grille de la cadence de la timeline, `rate` est le numérateur
//!   de la cadence — 25 pour 25 i/s, 24 000 pour 24000/1001 — et `value`
//!   le nombre de ticks de `1/rate` s ([`Timecode::rescale`]) : un numéro
//!   de trame pour une cadence entière, la trame × 1001 sinon. C'est la
//!   forme que les éditeurs attendent, une seule base pour tout le
//!   montage ;
//! - hors de la grille — un échantillon audio à 48 kHz, une demi-trame —,
//!   la fraction elle-même : `value = num`, `rate = den`. OTIO admet des
//!   bases différentes d'un instant à l'autre et les ramène l'une à
//!   l'autre par produit en croix, exact sur des entiers.
//!
//! Dans les deux cas `value / rate` vaut `num / den`, rien n'est arrondi.
//! Le prix d'une cadence à 1001 : `rate` y vaut 24 000, ce que `to_timecode`
//! d'OTIO ne sait pas afficher — un lecteur ramène l'instant à sa cadence,
//! sans perte.

use serde::Serialize;
use svarog_timeline::{Error as TimelineError, FrameRate, GridError, Timecode};

/// Un instant ou une durée : `value / rate` secondes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct RationalTime {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    rate: u32,
    value: i64,
}

impl RationalTime {
    /// `time` en ticks de `1/grid.num()` s s'il tombe sur cette grille,
    /// sa fraction telle quelle sinon.
    ///
    /// # Errors
    ///
    /// [`TimelineError::Overflow`] si le nombre de ticks sur la grille
    /// sort de `i64`.
    pub(super) fn exact(time: Timecode, grid: FrameRate) -> Result<Self, TimelineError> {
        match time.rescale(grid.num()) {
            Ok(ticks) => Ok(Self::new(ticks.num(), grid.num().get())),
            Err(TimelineError::Grid(GridError::Precision { .. })) => {
                Ok(Self::new(time.num(), time.den().get()))
            }
            Err(other) => Err(other),
        }
    }

    /// Zéro sur la grille : la durée d'un marqueur, le début d'un
    /// générateur.
    pub(super) fn zero(grid: FrameRate) -> Self {
        Self::new(0, grid.num().get())
    }

    const fn new(value: i64, rate: u32) -> Self {
        Self {
            schema: "RationalTime.1",
            rate,
            value,
        }
    }
}

/// Un intervalle : début et durée, chacun exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct TimeRange {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    start_time: RationalTime,
    duration: RationalTime,
}

impl TimeRange {
    /// L'intervalle `range` de la timeline.
    ///
    /// # Errors
    ///
    /// [`TimelineError::Overflow`] si une borne ne tient pas sur la grille.
    pub(super) fn exact(
        range: svarog_timeline::TimeRange,
        grid: FrameRate,
    ) -> Result<Self, TimelineError> {
        Ok(Self::new(
            RationalTime::exact(range.start(), grid)?,
            RationalTime::exact(range.duration(), grid)?,
        ))
    }

    /// `[0, duration)` : la partie jouée d'un générateur, qui n'a pas de
    /// début propre.
    ///
    /// # Errors
    ///
    /// [`TimelineError::Overflow`] si la durée ne tient pas sur la grille.
    pub(super) fn from_zero(duration: Timecode, grid: FrameRate) -> Result<Self, TimelineError> {
        Ok(Self::new(
            RationalTime::zero(grid),
            RationalTime::exact(duration, grid)?,
        ))
    }

    /// L'instant `at` seul, sans durée : un marqueur.
    ///
    /// # Errors
    ///
    /// [`TimelineError::Overflow`] si l'instant ne tient pas sur la grille.
    pub(super) fn instant(at: Timecode, grid: FrameRate) -> Result<Self, TimelineError> {
        Ok(Self::new(
            RationalTime::exact(at, grid)?,
            RationalTime::zero(grid),
        ))
    }

    const fn new(start_time: RationalTime, duration: RationalTime) -> Self {
        Self {
            schema: "TimeRange.1",
            start_time,
            duration,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use proptest::prelude::*;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn seconds(num: i64, den: u32) -> Result<Timecode, TimelineError> {
        Timecode::new(num, den)
    }

    #[test]
    fn an_instant_on_the_frame_grid_is_a_frame_count_at_the_frame_rate() -> TestResult {
        let two_seconds = RationalTime::exact(seconds(2, 1)?, FrameRate::FPS_25)?;
        assert_eq!((two_seconds.value, two_seconds.rate), (50, 25));
        // 2/50 s est une trame à 25 i/s, écrite dans une autre base.
        let one_frame = RationalTime::exact(seconds(2, 50)?, FrameRate::FPS_25)?;
        assert_eq!((one_frame.value, one_frame.rate), (1, 25));
        Ok(())
    }

    #[test]
    fn an_instant_off_the_grid_keeps_its_own_fraction() -> TestResult {
        let sample = RationalTime::exact(seconds(1, 48_000)?, FrameRate::FPS_25)?;
        assert_eq!((sample.value, sample.rate), (1, 48_000));
        let half_frame = RationalTime::exact(seconds(-1, 50)?, FrameRate::FPS_25)?;
        assert_eq!((half_frame.value, half_frame.rate), (-1, 50));
        Ok(())
    }

    /// À 24000/1001, la base est 24 000 : la trame 24, soit 1,001 s,
    /// s'écrit 24 024, et la trame 1, 1 001 — des entiers, pas 23,976.
    #[test]
    fn a_fractional_frame_rate_writes_its_numerator_as_the_rate() -> TestResult {
        let grid = FrameRate::FPS_23_976;
        let frame_24 = RationalTime::exact(seconds(1_001, 1_000)?, grid)?;
        assert_eq!((frame_24.value, frame_24.rate), (24_024, 24_000));
        let frame_1 = RationalTime::exact(seconds(1_001, 24_000)?, grid)?;
        assert_eq!((frame_1.value, frame_1.rate), (1_001, 24_000));
        Ok(())
    }

    #[test]
    fn a_tick_count_beyond_i64_is_an_overflow() -> TestResult {
        let widest = seconds(i64::MAX, 1)?;
        let error = RationalTime::exact(widest, FrameRate::FPS_25).err();
        assert!(
            matches!(error, Some(TimelineError::Overflow { .. })),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn json_names_the_schema_then_rate_then_value_as_integers() -> TestResult {
        let range = TimeRange::instant(seconds(2, 1)?, FrameRate::FPS_25)?;
        assert_eq!(
            serde_json::to_string(&range)?,
            concat!(
                r#"{"OTIO_SCHEMA":"TimeRange.1","#,
                r#""start_time":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":50},"#,
                r#""duration":{"OTIO_SCHEMA":"RationalTime.1","rate":25,"value":0}}"#
            )
        );
        Ok(())
    }

    #[test]
    fn from_zero_starts_at_zero_and_lasts_the_duration() -> TestResult {
        let range = TimeRange::from_zero(seconds(3, 1)?, FrameRate::FPS_25)?;
        assert_eq!((range.start_time.value, range.start_time.rate), (0, 25));
        assert_eq!((range.duration.value, range.duration.rate), (75, 25));
        let placed = svarog_timeline::TimeRange::new(seconds(1, 48_000)?, seconds(2, 1)?)?;
        let exact = TimeRange::exact(placed, FrameRate::FPS_25)?;
        assert_eq!((exact.start_time.value, exact.start_time.rate), (1, 48_000));
        assert_eq!((exact.duration.value, exact.duration.rate), (50, 25));
        Ok(())
    }

    fn any_frame_rate() -> impl Strategy<Value = FrameRate> {
        prop_oneof![
            Just(FrameRate::FPS_24),
            Just(FrameRate::FPS_23_976),
            Just(FrameRate::FPS_25),
            Just(FrameRate::FPS_29_97),
            Just(FrameRate::FPS_60),
        ]
    }

    proptest! {
        // Une base ≤ 2^16 et un numérateur dans i32 : rien ne déborde, et
        // `value × den == num × rate`, en produits croisés, ne passe pas par
        // le code sous test.
        #[test]
        fn value_over_rate_is_the_timecode_exactly(
            num in any::<i32>(),
            den in 1..=u32::from(u16::MAX),
            grid in any_frame_rate(),
        ) {
            let time = Timecode::new(i64::from(num), den)?;
            let written = RationalTime::exact(time, grid)?;
            let left = i128::from(written.value) * i128::from(time.den().get());
            let right = i128::from(time.num()) * i128::from(written.rate);
            prop_assert_eq!(left, right);
            prop_assert!(written.rate == grid.num().get() || written.rate == time.den().get());
        }
    }
}
