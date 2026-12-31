//! Quand une étiquette en raffine une autre : la règle par laquelle un
//! catalogue de voix répond à une langue demandée
//! ([`Synthesizer::voices`]), la même pour chaque adaptateur.
//!
//! [`Synthesizer::voices`]: crate::Synthesizer::voices

use super::LanguageTag;

impl LanguageTag {
    /// `self` est `base` ou la raffine : même langue, et l'écriture comme
    /// la région de `base`, quand elle en a. `sr-Latn-RS` raffine `sr`,
    /// `sr-Latn` et `sr-RS` ; `sr` ne raffine pas `sr-Latn`.
    #[must_use]
    pub fn refines(&self, base: &Self) -> bool {
        self.language() == base.language()
            && base
                .script()
                .is_none_or(|script| self.script() == Some(script))
            && base
                .region()
                .is_none_or(|region| self.region() == Some(region))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_tag_refines_another_when_it_keeps_what_the_other_says() -> TestResult {
        for (candidate, base, expected) in [
            ("sr", "sr", true),
            ("sr-Latn-RS", "sr", true),
            ("sr-Latn-RS", "sr-Latn", true),
            ("sr-Latn-RS", "sr-RS", true),
            ("sr-Latn", "sr-Cyrl", false),
            ("sr", "sr-Latn", false),
            ("en-US", "en-GB", false),
            ("fr", "sr", false),
        ] {
            assert_eq!(
                LanguageTag::parse(candidate)?.refines(&LanguageTag::parse(base)?),
                expected,
                "{candidate} raffine {base}"
            );
        }
        Ok(())
    }
}
