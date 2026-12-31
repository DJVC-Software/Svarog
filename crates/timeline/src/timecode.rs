//! Instant ou durée en secondes, rationnel exact (ADR 0003).
//!
//! Deux valeurs sont égales, ordonnées et hachées **par valeur** : `1/2` et
//! `2/4` sont le même instant. La fraction est réduite par PGCD à la
//! construction et après chaque calcul ; seuls [`Timecode::rescale`] et
//! [`Timecode::rescale_round`] rendent la fraction telle quelle dans la base
//! demandée, pour que [`Timecode::num`] y soit le nombre de ticks.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Instant ou durée, `num / den` secondes.
///
/// `num` est signé : une différence d'instants ou un décalage de ripple
/// peuvent être négatifs. `Display` donne `HH:MM:SS.mmm`, `Debug` la fraction ;
/// sérialisé, c'est la chaîne `"num/den"` dans sa base (`serialize.rs`).
///
/// ```
/// use svarog_timeline::{Error, FrameDisplay, FrameRate, GridError, ParseError, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let frame = Timecode::new(1, 25)?;
/// let sample = Timecode::new(1, 48_000)?;
/// // Exact, dans la plus petite base commune.
/// assert_eq!(frame.checked_add(sample)?, Timecode::new(1_921, 48_000)?);
/// // Égal par valeur : 2/50 est le même instant que 1/25.
/// assert_eq!(Timecode::new(2, 50)?, frame);
/// // Une trame à 25 i/s vaut 1920 échantillons à 48 kHz.
/// assert_eq!(frame.rescale(sample.den())?.num(), 1_920);
/// // Une trame à 29,97 i/s n'en est pas un multiple : refus, jamais d'arrondi caché.
/// let ntsc = Timecode::from_frames(1, FrameRate::FPS_29_97)?;
/// assert!(matches!(
///     ntsc.rescale(sample.den()),
///     Err(Error::Grid(GridError::Precision { .. })),
/// ));
/// // Un décimal écrit se lit exact ; tout autre texte est refusé.
/// assert_eq!(Timecode::from_decimal("1.5")?, Timecode::new(3, 2)?);
/// let refused = Timecode::from_decimal("N/A");
/// assert!(matches!(refused, Err(Error::Parse(ParseError::InvalidDecimal { .. }))));
/// // À l'affichage : l'heure murale à la milliseconde, ou un compteur de trames.
/// let minute_and_a_half = Timecode::new(90, 1)?;
/// assert_eq!(minute_and_a_half.to_string(), "00:01:30.000");
/// let frames: FrameDisplay = minute_and_a_half.frame_display(FrameRate::FPS_25);
/// assert_eq!(frames.to_string(), "00:01:30:00");
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(
    try_from = "crate::serialize::RationalText",
    into = "crate::serialize::RationalText"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^(0|-?[1-9][0-9]*)/[1-9][0-9]*$")))]
pub struct Timecode {
    pub(crate) num: i64,
    pub(crate) den: NonZeroU32,
}

impl Timecode {
    /// `0/1` s : l'origine de la timeline, et la durée d'une timeline
    /// vide.
    ///
    /// Une constante plutôt qu'un [`Timecode::new(0, 1)`](Timecode::new) :
    /// celui-ci rend un `Result` que son appelant doit acheminer, là où
    /// l'origine ne peut pas refuser.
    pub const ZERO: Self = Self {
        num: 0,
        den: NonZeroU32::MIN,
    };

    /// Construit `num / den` secondes, réduit par PGCD.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroDenominator`] si `den == 0`.
    pub fn new(num: i64, den: u32) -> Result<Self, Error> {
        let den = NonZeroU32::new(den).ok_or(Error::ZeroDenominator)?;
        Ok(Self::reduced(num, den))
    }

    /// Numérateur, dans la base portée par la valeur.
    #[must_use]
    pub const fn num(self) -> i64 {
        self.num
    }

    /// Dénominateur : la base de temps portée par la valeur.
    #[must_use]
    pub const fn den(self) -> NonZeroU32 {
        self.den
    }

    /// Réduit une fraction qui tient déjà dans les bornes du type.
    pub(crate) fn reduced(num: i64, den: NonZeroU32) -> Self {
        match Self::fit(i128::from(num), i128::from(den.get())) {
            Some(reduced) => reduced,
            // Réduire ne fait que diviser : |num| ne grandit pas, et den / pgcd
            // vaut au moins 1 puisque le PGCD divise den.
            None => unreachable!("une fraction réduite tient dans les bornes de son entrée"),
        }
    }

    /// Réduit `num / den` par PGCD et vérifie que le résultat tient dans
    /// `i64 / u32`. `None` : débordement, l'appelant nomme l'opération.
    ///
    /// `den ≥ 1` ; les intermédiaires des appelants sont bornés par
    /// `i64 × u32 × 2`, loin des limites de `i128`.
    pub(crate) fn fit(num: i128, den: i128) -> Option<Self> {
        let divisor = gcd(num.abs(), den);
        let den = u32::try_from(den / divisor)
            .ok()
            .and_then(NonZeroU32::new)?;
        let num = i64::try_from(num / divisor).ok()?;
        Some(Self { num, den })
    }
}

/// PGCD d'Euclide ; `a ≥ 0` et `b ≥ 1`, donc le résultat est `≥ 1`.
pub(crate) const fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let rest = a % b;
        a = b;
        b = rest;
    }
    a
}

// Produits en croix en `i128` : deux fractions de bases différentes se
// comparent sans PGCD ni division.
fn cross(left: Timecode, right: Timecode) -> (i128, i128) {
    (
        i128::from(left.num) * i128::from(right.den.get()),
        i128::from(right.num) * i128::from(left.den.get()),
    )
}

impl PartialEq for Timecode {
    fn eq(&self, other: &Self) -> bool {
        let (left, right) = cross(*self, *other);
        left == right
    }
}

impl Eq for Timecode {}

impl Ord for Timecode {
    fn cmp(&self, other: &Self) -> Ordering {
        let (left, right) = cross(*self, *other);
        left.cmp(&right)
    }
}

impl PartialOrd for Timecode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// Deux valeurs égales ont la même forme réduite : c'est elle qu'on hache.
impl Hash for Timecode {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let reduced = Self::reduced(self.num, self.den);
        reduced.num.hash(state);
        reduced.den.hash(state);
    }
}

impl fmt::Debug for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error as StdError;
    use std::hash::{BuildHasher, RandomState};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn new_refuses_a_zero_denominator() {
        assert_eq!(Timecode::new(1, 0), Err(Error::ZeroDenominator));
    }

    #[test]
    fn new_reduces_by_gcd() -> TestResult {
        let half = Timecode::new(-6, 12)?;
        assert_eq!((half.num(), half.den().get()), (-1, 2));
        let zero = Timecode::new(0, 48_000)?;
        assert_eq!((zero.num(), zero.den().get()), (0, 1));
        Ok(())
    }

    #[test]
    fn equal_values_in_different_bases_are_equal_and_hash_alike() -> TestResult {
        let half = Timecode::new(1, 2)?;
        let two_quarters = half.rescale(NonZeroU32::try_from(4)?)?;
        assert_eq!(
            two_quarters.den().get(),
            4,
            "la base demandée est conservée"
        );
        assert_eq!(half, two_quarters);
        let hasher = RandomState::new();
        assert_eq!(hasher.hash_one(half), hasher.hash_one(two_quarters));
        Ok(())
    }

    #[test]
    fn ordering_is_by_value_not_by_fields() -> TestResult {
        // Champ à champ, 1/3 < 2/7 (1 < 2) ; en valeur, 1/3 > 2/7.
        let third = Timecode::new(1, 3)?;
        let two_sevenths = Timecode::new(2, 7)?;
        assert!(third > two_sevenths);
        assert!(Timecode::new(-1, 3)? < Timecode::new(-2, 7)?);
        let ordered: Vec<_> = BTreeSet::from([third, two_sevenths, Timecode::new(0, 1)?])
            .into_iter()
            .collect();
        assert_eq!(ordered, [Timecode::new(0, 1)?, two_sevenths, third]);
        Ok(())
    }

    #[test]
    fn debug_shows_the_fraction() -> TestResult {
        assert_eq!(format!("{:?}", Timecode::new(1_001, 30_000)?), "1001/30000");
        Ok(())
    }
}
