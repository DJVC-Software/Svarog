//! La traduction d'un refus du domaine timeline en refus de ce crate.
//!
//! Le compilateur et l'écriture d'un script ASS appellent les lectures et
//! calculs sur le temps de `timeline` — `segments`, `checked_add`,
//! `checked_sub`, `rescale_round`, `from_frames`, `frame_containing` — et
//! chacune ne documente qu'un refus, `Overflow`. C'est le seul qui se
//! traduise ; le reste serait un contrat rompu de l'autre côté.
//!
//! **Une exception, et elle s'argumente appelant par appelant :
//! [`TimeRange::new`].** Elle documente aussi `EmptyRange`, et n'entre
//! donc pas dans la liste ci-dessus par sa seule signature. Il n'y a pas
//! de règle générale ici, seulement des arguments écrits :
//!
//! - `compile/text/stack.rs` lui passe la durée d'une **intersection non
//!   vide** ; or la durée d'un [`TimeRange`] est strictement positive par
//!   construction — c'est l'invariant que `new` pose lui-même.
//!   `EmptyRange` ne peut donc pas naître de cet appel. Ce n'est pas
//!   qu'une phrase : la propriété de `stack.rs` joue ce point d'appel sur
//!   un millier de couples calque/fenêtre, et une panique d'ici l'y
//!   ferait tomber.
//! - `compile/single.rs` lui passe la durée d'**une trame**,
//!   `Timecode::from_frames(1, rate)`, strictement positive parce qu'une
//!   [`FrameRate`] l'est : l'intervalle qu'il en fait est celui de la
//!   trame demandée, jamais vide.
//!
//! Un appelant de plus écrit le sien, ou passe par un `match` explicite
//! comme `domain/range.rs` le fait pour `frames_at` — dont le refus
//! `Precision` ne se traduit pas ici.
//!
//! [`FrameRate`]: svarog_timeline::FrameRate
//! [`TimeRange`]: svarog_timeline::TimeRange
//! [`TimeRange::new`]: svarog_timeline::TimeRange::new

use crate::domain::error::Error;

/// Le refus du domaine timeline sous la variante du crate.
///
/// La variante ne porte pas l'erreur elle-même, seulement le calcul qui a
/// débordé : `Error` n'a pas de destructeur (`error.rs`).
pub(crate) fn overflow(error: svarog_timeline::Error) -> Error {
    match error {
        svarog_timeline::Error::Overflow { operation } => Error::TimeOverflow { operation },
        // Chacune des fonctions citées en en-tête liste `Overflow` comme
        // seule erreur ; toute autre variante serait un contrat rompu du
        // côté de `timeline`, pas un cas de ce crate.
        other => unreachable!("le domaine timeline ne refuse ici que par Overflow : {other}"),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Operation, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_timeline_overflow_is_translated_with_its_calculation() -> TestResult {
        let widest = Timecode::new(i64::MAX, 1)?;
        let operation = Operation::Add(widest, Timecode::new(1, 1)?);
        let translated = overflow(svarog_timeline::Error::Overflow { operation });
        assert!(
            matches!(translated, Error::TimeOverflow { operation: kept } if kept == operation),
            "{translated:?}"
        );
        Ok(())
    }
}
