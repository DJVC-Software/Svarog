//! Addition, soustraction, multiplication, division : des méthodes qui
//! rendent `Result`.
//!
//! Pas d'`Add`, `Sub`, `Mul` ni `Div` de `std` : un opérateur ne peut ni
//! rendre une erreur ni paniquer, et l'ADR 0003 refuse tout débordement
//! silencieux. Les intermédiaires se calculent en `i128`, le résultat est
//! réduit par PGCD avant d'être jugé : `i64::MAX / 3 × 3` tient.

use crate::error::{Error, Operation};
use crate::ratio::Ratio;
use crate::timecode::{Timecode, gcd};

impl Timecode {
    /// `self + other`, exact, dans la plus petite base commune.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la somme sort de `i64` ou sa base de `u32`.
    pub fn checked_add(self, other: Self) -> Result<Self, Error> {
        self.combine(other, 1).ok_or(Error::Overflow {
            operation: Operation::Add(self, other),
        })
    }

    /// `self - other`, exact, dans la plus petite base commune.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la différence sort de `i64` ou sa base de `u32`.
    pub fn checked_sub(self, other: Self) -> Result<Self, Error> {
        self.combine(other, -1).ok_or(Error::Overflow {
            operation: Operation::Sub(self, other),
        })
    }

    /// `self × factor`, exact.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si le produit réduit sort de `i64`.
    pub fn checked_mul(self, factor: i64) -> Result<Self, Error> {
        let num = i128::from(self.num) * i128::from(factor);
        Self::fit(num, i128::from(self.den.get())).ok_or(Error::Overflow {
            operation: Operation::Mul(self, factor),
        })
    }

    /// `self ÷ by`, exact : une durée de source à la vitesse `by`.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroSpeed`] si `by` vaut zéro ; [`Error::Overflow`] si le
    /// quotient réduit sort de `i64` ou sa base de `u32`.
    pub fn checked_div(self, by: Ratio) -> Result<Self, Error> {
        if by.num() == 0 {
            return Err(Error::ZeroSpeed);
        }
        let num = i128::from(self.num) * i128::from(by.den().get());
        // `by.num() ≥ 1` : la base reste strictement positive.
        let den = i128::from(self.den.get()) * i128::from(by.num());
        Self::fit(num, den).ok_or(Error::Overflow {
            operation: Operation::Div(self, by),
        })
    }

    /// `self × by`, exact : un décalage sur la piste ramené dans la source
    /// à la vitesse `by`, l'inverse de [`Timecode::checked_div`].
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si le produit réduit sort de `i64` ou sa base de
    /// `u32`.
    pub fn checked_mul_ratio(self, by: Ratio) -> Result<Self, Error> {
        let num = i128::from(self.num) * i128::from(by.num());
        let den = i128::from(self.den.get()) * i128::from(by.den().get());
        Self::fit(num, den).ok_or(Error::Overflow {
            operation: Operation::MulRatio(self, by),
        })
    }

    /// `self + sign × other` sur le PPCM des deux bases. `sign` vaut `±1` ; la
    /// négation se fait en `i128`, où `-i64::MIN` existe.
    fn combine(self, other: Self, sign: i128) -> Option<Self> {
        let (left_den, right_den) = (i128::from(self.den.get()), i128::from(other.den.get()));
        let common = left_den / gcd(left_den, right_den) * right_den;
        let left = i128::from(self.num) * (common / left_den);
        let right = i128::from(other.num) * (common / right_den);
        Self::fit(left + sign * right, common)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn adding_a_sample_and_a_frame_is_exact() -> TestResult {
        let sample = Timecode::new(1, 48_000)?;
        let frame = Timecode::new(1, 30)?;
        assert_eq!(sample.checked_add(frame)?, Timecode::new(1_601, 48_000)?);
        Ok(())
    }

    #[test]
    fn subtracting_returns_to_the_start() -> TestResult {
        let sample = Timecode::new(1, 48_000)?;
        let frame = Timecode::new(1, 30)?;
        assert_eq!(sample.checked_add(frame)?.checked_sub(frame)?, sample);
        assert_eq!(sample.checked_sub(frame)?, Timecode::new(-1_599, 48_000)?);
        Ok(())
    }

    #[test]
    fn a_common_base_beyond_u32_is_an_overflow_that_names_the_operands() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : leur PPCM dépasse u32.
        let left = Timecode::new(1, 65_536)?;
        let right = Timecode::new(1, 65_537)?;
        let expected = Error::Overflow {
            operation: Operation::Add(left, right),
        };
        assert_eq!(left.checked_add(right), Err(expected.clone()));
        assert_eq!(
            expected.to_string(),
            "1/65536 + 1/65537 : résultat hors de l'étendue de Timecode"
        );
        Ok(())
    }

    #[test]
    fn multiplying_reduces_before_judging_the_overflow() -> TestResult {
        // 3 ne divise pas i64::MAX : le produit brut dépasse i64, le réduit tient.
        let third = Timecode::new(i64::MAX, 3)?;
        assert_eq!(third.checked_mul(3)?, Timecode::new(i64::MAX, 1)?);
        assert!(matches!(
            third.checked_mul(4),
            Err(Error::Overflow {
                operation: Operation::Mul(..)
            })
        ));
        Ok(())
    }

    #[test]
    fn dividing_by_a_ratio_is_exact_and_reduced() -> TestResult {
        let frame = Timecode::new(1_001, 30_000)?;
        assert_eq!(
            frame.checked_div(Ratio::new(2, 1)?)?,
            Timecode::new(1_001, 60_000)?
        );
        assert_eq!(
            frame.checked_div(Ratio::new(1, 2)?)?,
            Timecode::new(1_001, 15_000)?
        );
        // 3/2 : les facteurs communs disparaissent avant d'être jugés.
        let quotient = Timecode::new(3, 4)?.checked_div(Ratio::new(3, 2)?)?;
        assert_eq!((quotient.num(), quotient.den().get()), (1, 2));
        Ok(())
    }

    #[test]
    fn dividing_by_zero_is_a_zero_speed_not_an_overflow() -> TestResult {
        let frame = Timecode::new(1, 25)?;
        let refused = frame.checked_div(Ratio::new(0, 1)?);
        assert_eq!(refused, Err(Error::ZeroSpeed));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("vitesse nulle".to_owned())
        );
        assert_eq!(
            Timecode::new(0, 1)?.checked_div(Ratio::new(0, 7)?),
            Err(Error::ZeroSpeed),
            "zéro divisé par zéro n'est pas plus défini"
        );
        Ok(())
    }

    #[test]
    fn a_quotient_whose_base_leaves_the_type_is_an_overflow_naming_the_operands() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : la base du quotient
        // dépasse u32.
        let sample = Timecode::new(1, 65_536)?;
        let speed = Ratio::new(65_537, 1)?;
        let expected = Error::Overflow {
            operation: Operation::Div(sample, speed),
        };
        assert_eq!(sample.checked_div(speed), Err(expected.clone()));
        assert_eq!(
            expected.to_string(),
            "1/65536 ÷ 65537/1 : résultat hors de l'étendue de Timecode"
        );
        Ok(())
    }

    #[test]
    fn multiplying_by_a_ratio_is_exact_and_reduced() -> TestResult {
        let half_frame = Timecode::new(1_001, 60_000)?;
        assert_eq!(
            half_frame.checked_mul_ratio(Ratio::new(2, 1)?)?,
            Timecode::new(1_001, 30_000)?
        );
        // 1001/48000 s de piste à 24000/1001 : une demi-seconde de source.
        let tick = Timecode::new(1_001, 48_000)?;
        let ntsc = Ratio::new(24_000, 1_001)?;
        let product = tick.checked_mul_ratio(ntsc)?;
        assert_eq!((product.num(), product.den().get()), (1, 2));
        assert_eq!(
            Timecode::new(-3, 4)?.checked_mul_ratio(Ratio::new(0, 1)?)?,
            Timecode::new(0, 1)?
        );
        Ok(())
    }

    #[test]
    fn a_product_whose_base_leaves_the_type_is_an_overflow_naming_the_operands() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : la base du produit
        // dépasse u32.
        let sample = Timecode::new(1, 65_536)?;
        let by = Ratio::new(1, 65_537)?;
        let expected = Error::Overflow {
            operation: Operation::MulRatio(sample, by),
        };
        assert_eq!(sample.checked_mul_ratio(by), Err(expected.clone()));
        assert_eq!(
            expected.to_string(),
            "1/65536 × 1/65537 : résultat hors de l'étendue de Timecode"
        );
        Ok(())
    }

    #[test]
    fn subtracting_i64_min_overflows_instead_of_wrapping() -> TestResult {
        let lowest = Timecode::new(i64::MIN, 1)?;
        let zero = Timecode::new(0, 1)?;
        assert_eq!(lowest.checked_sub(lowest)?, zero);
        assert!(matches!(
            zero.checked_sub(lowest),
            Err(Error::Overflow {
                operation: Operation::Sub(..)
            })
        ));
        Ok(())
    }

    // Dénominateurs ≤ 2^16 : leur PPCM tient dans u32. Numérateurs dans i32 :
    // portés au PPCM, ils restent sous 2^48, et leur somme aussi. Aucun
    // débordement possible, donc chaque échec est une faute d'arithmétique.
    fn timecode() -> impl Strategy<Value = Timecode> {
        (any::<i32>(), 1..=u32::from(u16::MAX))
            .prop_filter_map("dénominateur nul", |(num, den)| {
                Timecode::new(i64::from(num), den).ok()
            })
    }

    // Termes ≤ 2^16 : le quotient d'un `timecode()` par cette vitesse a une
    // base sous 2^32 et un numérateur sous 2^48 ; le produit qui suit réduit
    // vers la valeur de départ. Aucun débordement possible.
    fn speed() -> impl Strategy<Value = Ratio> {
        (1..=i64::from(u16::MAX), 1..=u32::from(u16::MAX))
            .prop_filter_map("vitesse hors bornes", |(num, den)| {
                Ratio::new(num, den).ok()
            })
    }

    proptest! {
        #[test]
        fn adding_then_subtracting_returns_to_the_start(a in timecode(), b in timecode()) {
            prop_assert_eq!(a.checked_add(b)?.checked_sub(b)?, a);
        }

        #[test]
        fn dividing_then_multiplying_by_the_speed_returns_to_the_start(
            a in timecode(),
            speed in speed()
        ) {
            prop_assert_eq!(a.checked_div(speed)?.checked_mul_ratio(speed)?, a);
        }

        #[test]
        fn addition_commutes(a in timecode(), b in timecode()) {
            prop_assert_eq!(a.checked_add(b)?, b.checked_add(a)?);
        }

        #[test]
        fn comparison_agrees_with_the_sign_of_the_difference(a in timecode(), b in timecode()) {
            let zero = Timecode::new(0, 1)?;
            prop_assert_eq!(a.cmp(&b), a.checked_sub(b)?.cmp(&zero));
        }
    }
}
