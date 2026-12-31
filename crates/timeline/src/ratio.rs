//! Rapport sans unité, jamais négatif : la vitesse de lecture d'un clip, la
//! position d'un calque dans l'image.
//!
//! Un rationnel réduit, comme [`Timecode`] et [`FrameRate`](crate::FrameRate).
//! `2/1` joue la source deux fois plus vite, `1/2` deux fois plus lentement ;
//! `9/10` de la hauteur pose un tiers inférieur. Le négatif est refusé : la
//! lecture inversée n'est pas prise en charge au MVP, et une proportion
//! négative sort de l'image. Le zéro est admis, c'est le bord de l'image ;
//! comme vitesse, il est refusé là où l'on divise par lui
//! ([`Timecode::checked_div`]).

use std::fmt;
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::serialize::RationalText;
use crate::timecode::Timecode;

/// Rapport `num / den`, `num ≥ 0`, fraction réduite.
///
/// Deux valeurs sont égales et hachées par valeur : `1/2` et `2/4` sont le
/// même rapport. `Debug` donne la fraction ; sérialisé, c'est la chaîne
/// `"num/den"`, comme un [`Timecode`]. La valeur par défaut est `1` : la
/// vitesse normale.
///
/// ```
/// use svarog_timeline::{Error, Ratio, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// // Deux secondes de source à vitesse double occupent une seconde de piste.
/// let double = Ratio::new(2, 1)?;
/// let source = Timecode::new(2, 1)?;
/// assert_eq!(source.checked_div(double)?, Timecode::new(1, 1)?);
/// assert_eq!(Ratio::new(2, 4)?, Ratio::HALF);
/// assert_eq!(Ratio::default(), Ratio::new(1, 1)?);
/// assert!(matches!(Ratio::new(-1, 2), Err(Error::NegativeRatio { .. })));
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    try_from = "crate::serialize::RationalText",
    into = "crate::serialize::RationalText"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^(0|[1-9][0-9]*)/[1-9][0-9]*$")))]
pub struct Ratio {
    num: i64,
    den: NonZeroU32,
}

impl Ratio {
    /// `1/2` : le milieu de l'image, position par défaut d'un calque.
    pub const HALF: Self = match NonZeroU32::new(2) {
        Some(den) => Self { num: 1, den },
        // Évalué à la compilation : un zéro ici refuse le build.
        None => unreachable!(),
    };

    /// Construit `num / den`, réduit par PGCD.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroDenominator`] si `den == 0` ; [`Error::NegativeRatio`] si
    /// `num < 0`.
    pub fn new(num: i64, den: u32) -> Result<Self, Error> {
        let den = NonZeroU32::new(den).ok_or(Error::ZeroDenominator)?;
        if num < 0 {
            return Err(Error::NegativeRatio { num, den });
        }
        // La réduction est celle de `Timecode` : un seul PGCD dans le domaine.
        let reduced = Timecode::reduced(num, den);
        Ok(Self {
            num: reduced.num(),
            den: reduced.den(),
        })
    }

    /// Numérateur, jamais négatif.
    #[must_use]
    pub const fn num(self) -> i64 {
        self.num
    }

    /// Dénominateur.
    #[must_use]
    pub const fn den(self) -> NonZeroU32 {
        self.den
    }

    /// `num ≤ den` : une proportion, au plus le tout.
    pub(crate) fn is_at_most_one(self) -> bool {
        self.num <= i64::from(self.den.get())
    }
}

impl Default for Ratio {
    /// `1` : la source est lue à sa vitesse.
    fn default() -> Self {
        Self {
            num: 1,
            den: NonZeroU32::MIN,
        }
    }
}

impl fmt::Debug for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

impl From<Ratio> for RationalText {
    fn from(ratio: Ratio) -> Self {
        Self::new(ratio.num, ratio.den)
    }
}

impl TryFrom<RationalText> for Ratio {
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

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn new_reduces_by_gcd_and_compares_by_value() -> TestResult {
        let double = Ratio::new(4, 2)?;
        assert_eq!((double.num(), double.den().get()), (2, 1));
        assert_eq!(double, Ratio::new(2, 1)?);
        assert_eq!(Ratio::new(2, 4)?, Ratio::HALF);
        Ok(())
    }

    #[test]
    fn new_accepts_zero_as_the_edge_of_the_image() -> TestResult {
        let zero = Ratio::new(0, 25)?;
        assert_eq!((zero.num(), zero.den().get()), (0, 1), "réduit à 0/1");
        assert_eq!(zero, Ratio::new(0, 1)?);
        assert!(zero.is_at_most_one());
        Ok(())
    }

    #[test]
    fn new_refuses_a_negative_ratio() -> TestResult {
        let refused = Ratio::new(-2, 4);
        assert_eq!(
            refused,
            Err(Error::NegativeRatio {
                num: -2,
                den: NonZeroU32::try_from(4)?,
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("rapport -2/4 négatif".to_owned())
        );
        assert!(matches!(
            Ratio::new(i64::MIN, 1),
            Err(Error::NegativeRatio { num: i64::MIN, .. })
        ));
        Ok(())
    }

    #[test]
    fn new_refuses_a_zero_denominator() {
        assert_eq!(Ratio::new(1, 0), Err(Error::ZeroDenominator));
        assert_eq!(
            Ratio::new(-1, 0),
            Err(Error::ZeroDenominator),
            "le dénominateur est jugé avant le numérateur"
        );
    }

    #[test]
    fn default_is_normal_speed() -> TestResult {
        assert_eq!(Ratio::default(), Ratio::new(1, 1)?);
        assert_eq!(Ratio::default(), Ratio::new(30, 30)?);
        Ok(())
    }

    #[test]
    fn at_most_one_is_the_closed_upper_bound() -> TestResult {
        assert!(Ratio::new(5, 5)?.is_at_most_one(), "un est le bord");
        assert!(Ratio::new(9, 10)?.is_at_most_one());
        assert!(!Ratio::new(11, 10)?.is_at_most_one());
        assert!(!Ratio::new(2, 1)?.is_at_most_one());
        Ok(())
    }

    #[test]
    fn debug_shows_the_fraction() -> TestResult {
        assert_eq!(format!("{:?}", Ratio::new(3, 2)?), "3/2");
        assert_eq!(format!("{:?}", Ratio::new(6, 9)?), "2/3");
        assert_eq!(format!("{:?}", Ratio::default()), "1/1");
        Ok(())
    }

    #[test]
    fn json_is_the_fraction_and_round_trips() -> TestResult {
        let nine_tenths = Ratio::new(9, 10)?;
        let json = serde_json::to_string(&nine_tenths)?;
        assert_eq!(json, "\"9/10\"");
        assert_eq!(serde_json::from_str::<Ratio>(&json)?, nine_tenths);
        assert_eq!(serde_json::from_str::<Ratio>("\"2/4\"")?, Ratio::HALF);
        assert_eq!(serde_json::from_str::<Ratio>("\"0/1\"")?, Ratio::new(0, 1)?);
        Ok(())
    }

    #[test]
    fn json_refuses_a_float_a_negative_ratio_and_a_second_spelling() {
        let refused = |json: &str| serde_json::from_str::<Ratio>(json).map_err(|e| e.to_string());
        assert_eq!(
            refused("\"0.5\""),
            Err("« 0.5 » n'est pas une fraction num/den".to_owned())
        );
        assert_eq!(
            refused("\"-1/2\""),
            Err("rapport -1/2 négatif".to_owned()),
            "lu comme un entier signé, puis refusé par la règle"
        );
        assert_eq!(
            refused("\"+1/2\""),
            Err("« +1/2 » n'est pas une fraction num/den".to_owned()),
            "une seule écriture par valeur"
        );
    }
}
