//! L'avancement d'un rendu, de 0 à 100.

use serde::{Deserialize, Serialize};

use super::error::Error;

/// Part du rendu déjà faite, en pour cent.
///
/// Un type construit est un type valide (docs/INGENIERIE.md § 3.4) :
/// [`Percent::new`] refuse au-delà de 100, et la relecture passe par lui —
/// `deny_unknown_fields` sur [`Progress`](super::Progress) ne borne pas les
/// valeurs. Sérialisé comme l'entier qu'il enveloppe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Percent(u8);

impl Percent {
    /// `value` pour cent, au plus 100.
    ///
    /// # Errors
    ///
    /// [`Error::PercentOutOfRange`] au-delà de 100.
    pub fn new(value: u8) -> Result<Self, Error> {
        if value > 100 {
            return Err(Error::PercentOutOfRange { value });
        }
        Ok(Self(value))
    }

    /// La valeur, de 0 à 100.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percent {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self, Error> {
        Self::new(value)
    }
}

impl From<Percent> for u8 {
    fn from(percent: Percent) -> Self {
        percent.0
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_bounds_are_accepted_and_written_as_the_integer() -> TestResult {
        assert_eq!(Percent::new(0)?.value(), 0);
        assert_eq!(Percent::new(100)?.value(), 100);
        let json = serde_json::to_string(&Percent::new(48)?)?;
        assert_eq!(json, "48");
        assert_eq!(serde_json::from_str::<Percent>(&json)?, Percent::new(48)?);
        assert!(
            Percent::new(1)? < Percent::new(99)?,
            "l'ordre est celui de l'avancement"
        );
        Ok(())
    }

    #[test]
    fn above_one_hundred_is_refused_at_construction_and_on_reading() {
        let refusal = Percent::new(101)
            .map_or_else(|error| error.to_string(), |ok| format!("accepté : {ok:?}"));
        assert_eq!(refusal, "avancement 101 % : attendu au plus 100");
        let read = serde_json::from_str::<Percent>("200").map_err(|error| error.to_string());
        assert!(
            read.is_err_and(|message| message.starts_with("avancement 200 % : attendu au plus 100")),
            "la relecture passe par le même refus que la construction"
        );
    }
}
