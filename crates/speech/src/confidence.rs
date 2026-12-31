//! Confiance d'un moteur dans ce qu'il a reconnu : une probabilité, `[0, 1]`.
//!
//! Un [`Ratio`] borné, jamais un flottant (ADR 0003) : la probabilité `f32`
//! d'un moteur est convertie une fois, dans l'adaptateur, avec un arrondi
//! explicite. Le domaine compare et sérialise des entiers.

use serde::{Deserialize, Serialize};
use svarog_timeline::Ratio;

use crate::error::Error;

/// Probabilité `num / den`, `0 ≤ num ≤ den`.
///
/// Sérialisée comme le rapport qu'elle enveloppe, `"9/10"`, et relue par
/// [`Confidence::new`] : un fichier ne dépasse pas `1` non plus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Ratio", into = "Ratio")]
pub struct Confidence(Ratio);

impl Confidence {
    /// Borne `value` à `1` ; le zéro et le un sont admis.
    ///
    /// # Errors
    ///
    /// [`Error::ConfidenceAboveOne`] si `value > 1`.
    pub fn new(value: Ratio) -> Result<Self, Error> {
        if value.num() > i64::from(value.den().get()) {
            return Err(Error::ConfidenceAboveOne { value });
        }
        Ok(Self(value))
    }

    /// Le rapport, `0 ≤ num ≤ den`.
    #[must_use]
    pub const fn get(self) -> Ratio {
        self.0
    }
}

impl TryFrom<Ratio> for Confidence {
    type Error = Error;

    fn try_from(value: Ratio) -> Result<Self, Error> {
        Self::new(value)
    }
}

impl From<Confidence> for Ratio {
    fn from(confidence: Confidence) -> Self {
        confidence.0
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn new_accepts_zero_to_one_inclusive() -> TestResult {
        for (num, den) in [(0, 1), (1, 2), (9, 10), (1, 1), (10, 10)] {
            let ratio = Ratio::new(num, den)?;
            assert_eq!(Confidence::new(ratio)?.get(), ratio, "{num}/{den}");
        }
        Ok(())
    }

    #[test]
    fn new_refuses_more_than_one() -> TestResult {
        let too_sure = Ratio::new(3, 2)?;
        let refused = Confidence::new(too_sure);
        assert_eq!(refused, Err(Error::ConfidenceAboveOne { value: too_sure }));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("confiance 3/2 supérieure à 1".to_owned())
        );
        Ok(())
    }

    #[test]
    fn json_is_the_fraction_and_round_trips() -> TestResult {
        let nine_tenths = Confidence::new(Ratio::new(9, 10)?)?;
        let json = serde_json::to_string(&nine_tenths)?;
        assert_eq!(json, "\"9/10\"");
        assert_eq!(serde_json::from_str::<Confidence>(&json)?, nine_tenths);
        Ok(())
    }

    #[test]
    fn json_refuses_more_than_one_and_a_float() {
        let refused =
            |json: &str| serde_json::from_str::<Confidence>(json).map_err(|e| e.to_string());
        assert_eq!(
            refused("\"3/2\""),
            Err("confiance 3/2 supérieure à 1".to_owned())
        );
        assert!(
            refused("0.9").is_err_and(|message| {
                message.starts_with("invalid type: floating point `0.9`, expected a string")
            }),
            "une probabilité est une fraction, jamais un flottant"
        );
    }
}
