//! Le facteur de qualité constante de `libx264` et `libx265`, de 0 à 51.

use serde::{Deserialize, Serialize};

use super::error::Error;

/// Facteur de qualité constante (CRF) : 0 sans perte, 51 au plus grossier.
///
/// Un type construit est un type valide (docs/INGENIERIE.md § 3.4) :
/// [`Crf::new`] refuse au-delà de 51, et la relecture passe par lui —
/// `deny_unknown_fields` sur [`Encoding`](super::Encoding) ne borne pas
/// les valeurs. Sérialisé comme l'entier qu'il enveloppe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Crf(u8);

impl Crf {
    /// Facteur `value`, au plus 51.
    ///
    /// `const` : la table des presets (`presets.rs`) en fait des
    /// constantes, évaluées à la compilation.
    ///
    /// # Errors
    ///
    /// [`Error::CrfOutOfRange`] au-delà de 51.
    pub const fn new(value: u8) -> Result<Self, Error> {
        if value > 51 {
            return Err(Error::CrfOutOfRange { value });
        }
        Ok(Self(value))
    }

    /// La valeur, de 0 à 51.
    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Crf {
    type Error = Error;

    fn try_from(value: u8) -> Result<Self, Error> {
        Self::new(value)
    }
}

impl From<Crf> for u8 {
    fn from(crf: Crf) -> Self {
        crf.0
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn zero_and_fifty_one_are_accepted() -> TestResult {
        assert_eq!(Crf::new(0)?.value(), 0);
        assert_eq!(Crf::new(51)?.value(), 51);
        Ok(())
    }

    #[test]
    fn a_crf_is_written_as_the_integer_and_round_trips() -> TestResult {
        let json = serde_json::to_string(&Crf::new(18)?)?;
        assert_eq!(json, "18");
        assert_eq!(serde_json::from_str::<Crf>(&json)?, Crf::new(18)?);
        Ok(())
    }

    #[test]
    fn above_fifty_one_is_refused_at_construction_and_on_reading() {
        let refusal =
            Crf::new(52).map_or_else(|error| error.to_string(), |ok| format!("accepté : {ok:?}"));
        assert_eq!(refusal, "CRF 52 : attendu au plus 51");
        let read = serde_json::from_str::<Crf>("99").map_err(|error| error.to_string());
        assert!(
            read.is_err_and(|message| message.starts_with("CRF 99 : attendu au plus 51")),
            "la relecture passe par le même refus que la construction"
        );
    }
}
