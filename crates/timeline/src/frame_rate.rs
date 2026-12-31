//! Cadence en trames par seconde, rationnelle : `24000/1001`, jamais `23.976`
//! (ADR 0003).

use std::fmt;
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::{Error, GridError};
use crate::serialize::RationalText;
use crate::timecode::Timecode;

/// Trames par seconde, `num / den`, fraction réduite.
///
/// `Debug` donne la fraction ; sérialisée, c'est la chaîne `"num/den"`,
/// comme un [`Timecode`], relue par [`FrameRate::new`]. Une cadence hors des
/// constantes (celle d'un média, lue par `ffprobe`) se construit par
/// [`FrameRate::new`].
///
/// ```
/// use svarog_timeline::{Error, FrameRate, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let ntsc = FrameRate::new(30_000, 1_001)?;
/// assert_eq!(ntsc, FrameRate::FPS_29_97);
/// // La trame 30 commence à 1001/1000 s, pas à 1 s : la cadence est exacte.
/// let thirtieth = Timecode::from_frames(30, ntsc)?;
/// assert_eq!(thirtieth, Timecode::new(1_001, 1_000)?);
/// assert_eq!(thirtieth.frames_at(ntsc)?, 30);
/// assert_eq!(format!("{ntsc:?}"), "30000/1001");
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    try_from = "crate::serialize::RationalText",
    into = "crate::serialize::RationalText"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^[1-9][0-9]*/[1-9][0-9]*$")))]
pub struct FrameRate {
    num: NonZeroU32,
    den: NonZeroU32,
}

impl FrameRate {
    /// 24 i/s : cinéma.
    pub const FPS_24: Self = Self::exact(24, 1);
    /// 24000/1001 i/s (« 23,976 ») : cinéma diffusé en NTSC.
    pub const FPS_23_976: Self = Self::exact(24_000, 1_001);
    /// 25 i/s : PAL.
    pub const FPS_25: Self = Self::exact(25, 1);
    /// 30 i/s.
    pub const FPS_30: Self = Self::exact(30, 1);
    /// 30000/1001 i/s (« 29,97 ») : NTSC.
    pub const FPS_29_97: Self = Self::exact(30_000, 1_001);
    /// 50 i/s : PAL progressif.
    pub const FPS_50: Self = Self::exact(50, 1);
    /// 60 i/s.
    pub const FPS_60: Self = Self::exact(60, 1);
    /// 60000/1001 i/s (« 59,94 ») : NTSC progressif.
    pub const FPS_59_94: Self = Self::exact(60_000, 1_001);

    /// Construit `num / den` trames par seconde, réduit par PGCD.
    ///
    /// # Errors
    ///
    /// [`GridError::ZeroFrameRate`] si `num == 0`, [`Error::ZeroDenominator`] si
    /// `den == 0`.
    pub fn new(num: u32, den: u32) -> Result<Self, Error> {
        // La réduction est celle de `Timecode` : un seul PGCD dans le domaine.
        let ratio = Timecode::new(i64::from(num), den)?;
        let num = u32::try_from(ratio.num())
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(GridError::ZeroFrameRate)?;
        Ok(Self {
            num,
            den: ratio.den(),
        })
    }

    /// Trames par `den()` secondes.
    #[must_use]
    pub const fn num(self) -> NonZeroU32 {
        self.num
    }

    /// Secondes pour `num()` trames.
    #[must_use]
    pub const fn den(self) -> NonZeroU32 {
        self.den
    }

    /// Constantes : littéraux non nuls et déjà réduits.
    const fn exact(num: u32, den: u32) -> Self {
        match (NonZeroU32::new(num), NonZeroU32::new(den)) {
            (Some(num), Some(den)) => Self { num, den },
            // Évalué à la compilation : un zéro ici refuse le build.
            _ => unreachable!(),
        }
    }
}

impl fmt::Debug for FrameRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

impl From<FrameRate> for RationalText {
    fn from(rate: FrameRate) -> Self {
        Self::new(rate.num, rate.den)
    }
}

impl TryFrom<RationalText> for FrameRate {
    type Error = Error;

    fn try_from(text: RationalText) -> Result<Self, Error> {
        let (num, den) = text.split()?;
        Self::new(num, den)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn new_reduces_by_gcd() -> TestResult {
        assert_eq!(FrameRate::new(60, 2)?, FrameRate::FPS_30);
        assert_eq!(FrameRate::new(48_000, 2_002)?, FrameRate::FPS_23_976);
        Ok(())
    }

    #[test]
    fn the_constants_are_reduced_fractions() -> TestResult {
        assert_eq!(FrameRate::new(30_000, 1_001)?, FrameRate::FPS_29_97);
        assert_eq!(FrameRate::new(60_000, 1_001)?, FrameRate::FPS_59_94);
        assert_eq!(FrameRate::new(25, 1)?, FrameRate::FPS_25);
        Ok(())
    }

    #[test]
    fn new_refuses_zero_frames_and_zero_seconds() {
        assert_eq!(FrameRate::new(0, 1), Err(GridError::ZeroFrameRate.into()));
        assert_eq!(FrameRate::new(25, 0), Err(Error::ZeroDenominator));
    }

    #[test]
    fn debug_shows_the_fraction() {
        assert_eq!(format!("{:?}", FrameRate::FPS_23_976), "24000/1001");
        assert_eq!(format!("{:?}", FrameRate::FPS_50), "50/1");
    }

    #[test]
    fn json_is_the_fraction_and_round_trips() -> Result<(), Box<dyn StdError>> {
        let json = serde_json::to_string(&FrameRate::FPS_29_97)?;
        assert_eq!(json, "\"30000/1001\"");
        assert_eq!(
            serde_json::from_str::<FrameRate>(&json)?,
            FrameRate::FPS_29_97
        );
        assert_eq!(
            serde_json::from_str::<FrameRate>("\"50/2\"")?,
            FrameRate::FPS_25,
            "relue par `new`, donc réduite"
        );
        Ok(())
    }

    #[test]
    fn json_refuses_a_float_a_zero_rate_and_a_negative_rate() {
        let refused =
            |json: &str| serde_json::from_str::<FrameRate>(json).map_err(|e| e.to_string());
        assert_eq!(
            refused("\"23.976\""),
            Err("« 23.976 » n'est pas une fraction num/den".to_owned())
        );
        assert_eq!(refused("\"0/1\""), Err("cadence nulle".to_owned()));
        assert_eq!(refused("\"25/0\""), Err("dénominateur nul".to_owned()));
        assert_eq!(
            refused("\"-25/1\""),
            Err("« -25/1 » n'est pas une fraction num/den".to_owned()),
            "les deux termes se lisent en u32 : un signe n'y a pas sa place"
        );
        assert!(refused("25").is_err(), "pas un entier nu");
    }
}
