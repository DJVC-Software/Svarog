//! Un décimal `chiffres[.chiffres]` en rationnel exact, lu chiffre à chiffre.
//!
//! C'est la forme sous laquelle ffmpeg imprime ce qu'il mesure : une durée
//! en secondes avec six décimales (`"10.000000"`), une cadence avec deux
//! (`36.76`), une vitesse avec trois chiffres significatifs (`1.62`), et
//! les instants que ses filtres écrivent au journal (`3.04`). Un `f64`
//! intermédiaire arrondirait `0.1` avant même la fraction ; ici `"5.04"`
//! devient `504/100`, réduit en `126/25`, exact (ADR 0003), et la seule
//! perte est celle que ffmpeg a déjà faite en imprimant.
//!
//! Une seule lecture, exposée en [`Timecode`] pour un instant ou une durée
//! et en [`Ratio`] pour un rapport. Le zéro passe : c'est un décimal. Qu'un
//! zéro ne soit pas une mesure — ffmpeg écrit `fps=0.00` avant la première
//! — est la règle de qui le lit, pas celle de la forme écrite.

use crate::error::{Error, ParseError};
use crate::ratio::Ratio;
use crate::timecode::Timecode;

/// Au-delà, `10^n` sort de `u32` : ffmpeg écrit au plus six décimales, on
/// en accepte neuf.
const MAX_FRACTION_DIGITS: usize = 9;

impl Timecode {
    /// `"10.000000"` → 10 s, `"5.04"` → 126/25 s, `".5"` → 1/2 s, `"0"` → 0 s.
    ///
    /// # Errors
    ///
    /// [`ParseError::InvalidDecimal`] pour tout ce qui n'est pas
    /// `chiffres[.chiffres]` : `N/A`, un signe, un exposant, plus de neuf
    /// décimales, ou une valeur qui ne tient pas dans `i64`.
    pub fn from_decimal(text: &str) -> Result<Self, Error> {
        let (num, den) = fraction(text).ok_or_else(|| invalid(text))?;
        // `den` est une puissance de dix : `new` ne refuse rien, il réduit.
        Self::new(num, den)
    }
}

impl Ratio {
    /// `"36.76"` → 919/25, `"1.5"` → 3/2, `"98.6"` → 493/5, `"0.00"` → 0/1.
    ///
    /// # Errors
    ///
    /// [`ParseError::InvalidDecimal`] pour tout ce qui n'est pas
    /// `chiffres[.chiffres]` : `N/A`, un signe, un exposant, plus de neuf
    /// décimales, ou une valeur qui ne tient pas dans `i64`.
    pub fn from_decimal(text: &str) -> Result<Self, Error> {
        let (num, den) = fraction(text).ok_or_else(|| invalid(text))?;
        // Lu sans signe sur une puissance de dix : `new` ne refuse rien.
        Self::new(num, den)
    }
}

/// `num / den`, `den` la puissance de dix des décimales ; `None` pour ce
/// qui n'est pas `chiffres[.chiffres]`.
fn fraction(text: &str) -> Option<(i64, u32)> {
    let (whole, decimals) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && decimals.is_empty() || decimals.len() > MAX_FRACTION_DIGITS {
        return None;
    }
    let den = 10u32.checked_pow(u32::try_from(decimals.len()).ok()?)?;
    let num = digits(whole)?
        .checked_mul(i64::from(den))?
        .checked_add(digits(decimals)?)?;
    Some((num, den))
}

// Vide vaut zéro : `"10."` et `".5"` sont des décimaux. `parse` accepterait
// un signe ; on ne lui donne que des chiffres.
fn digits(text: &str) -> Option<i64> {
    if text.is_empty() {
        return Some(0);
    }
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn invalid(text: &str) -> Error {
    Error::Parse(ParseError::InvalidDecimal {
        text: text.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn a_timecode_is_read_exactly_not_through_a_float() -> TestResult {
        assert_eq!(Timecode::from_decimal("10.000000")?, Timecode::new(10, 1)?);
        assert_eq!(Timecode::from_decimal("5.04")?, Timecode::new(126, 25)?);
        assert_eq!(Timecode::from_decimal("0.1")?, Timecode::new(1, 10)?);
        assert_eq!(
            Timecode::from_decimal("0.033333")?,
            Timecode::new(33_333, 1_000_000)?
        );
        assert_eq!(Timecode::from_decimal("7")?, Timecode::new(7, 1)?);
        assert_eq!(Timecode::from_decimal("10.")?, Timecode::new(10, 1)?);
        assert_eq!(Timecode::from_decimal(".5")?, Timecode::new(1, 2)?);
        assert_eq!(
            Timecode::from_decimal("0.123456789")?,
            Timecode::new(123_456_789, 1_000_000_000)?
        );
        Ok(())
    }

    #[test]
    fn a_ratio_is_read_exactly_not_through_a_float() -> TestResult {
        assert_eq!(Ratio::from_decimal("36.76")?, Ratio::new(919, 25)?);
        assert_eq!(Ratio::from_decimal("1.5")?, Ratio::new(3, 2)?);
        assert_eq!(Ratio::from_decimal("98.6")?, Ratio::new(493, 5)?);
        assert_eq!(Ratio::from_decimal("0.1")?, Ratio::new(1, 10)?);
        assert_eq!(Ratio::from_decimal("0.998")?, Ratio::new(499, 500)?);
        assert_eq!(Ratio::from_decimal("1")?, Ratio::new(1, 1)?);
        assert_eq!(Ratio::from_decimal("10.")?, Ratio::new(10, 1)?);
        assert_eq!(Ratio::from_decimal(".5")?, Ratio::new(1, 2)?);
        assert_eq!(
            Ratio::from_decimal("0.123456789")?,
            Ratio::new(123_456_789, 1_000_000_000)?
        );
        Ok(())
    }

    #[test]
    fn a_zero_is_a_decimal_like_any_other() -> TestResult {
        assert_eq!(Timecode::from_decimal("0")?, Timecode::new(0, 1)?);
        assert_eq!(Timecode::from_decimal("0.00")?, Timecode::new(0, 1)?);
        assert_eq!(Ratio::from_decimal("0")?, Ratio::new(0, 1)?);
        assert_eq!(Ratio::from_decimal("0.00")?, Ratio::new(0, 1)?);
        Ok(())
    }

    #[test]
    fn anything_but_unsigned_digits_is_refused_and_named() {
        for text in [
            "",
            ".",
            "N/A",
            "-1",
            "+1",
            "1e3",
            "1e+03",
            " 1",
            "1.5x",
            "1.0000000001",
            "99999999999999999999",
        ] {
            let refused = Error::Parse(ParseError::InvalidDecimal {
                text: text.to_owned(),
            });
            assert_eq!(
                Timecode::from_decimal(text),
                Err(refused.clone()),
                "« {text} »"
            );
            assert_eq!(Ratio::from_decimal(text), Err(refused), "« {text} »");
        }
        assert_eq!(
            Ratio::from_decimal("N/A").map_err(|error| error.to_string()),
            Err("« N/A » n'est pas un décimal chiffres[.chiffres]".to_owned())
        );
    }
}
