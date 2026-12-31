//! La valeur d'un réglage animé à un instant du clip.
//!
//! **En entiers** : la progression entre deux images clés est un
//! rationnel exact, ramenée en 65 536ᵉ (arrondi vers zéro) pour que la
//! courbe adoucie `3p² − 2p³` tienne en `i128` quelle que soit la base des
//! instants ; la valeur rendue est arrondie à l'entier le plus proche, la
//! moitié loin de zéro. L'écart à la courbe exacte reste sous une unité
//! sur toute l'étendue d'un réglage (32 768 au plus).

use crate::error::Error;
use crate::level::Level;
use crate::timecode::Timecode;

use super::{Animated, Ease, Keyframe};

/// Le pas de la progression : `p` se compte en `STEPS`ᵉ.
const STEPS: i128 = 1 << 16;

impl<const MIN: i32, const MAX: i32> Animated<MIN, MAX> {
    /// La valeur à `offset`, instant depuis le début du clip.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'écart entre `offset` et une image clé sort
    /// de l'étendue de [`Timecode`].
    pub fn at(&self, offset: Timecode) -> Result<Level<MIN, MAX>, Error> {
        let keys = match self {
            Self::Fixed(value) => return Ok(*value),
            Self::Keyed { keys } => keys.as_slice(),
        };
        let next = keys.partition_point(|key| key.at <= offset);
        match (next.checked_sub(1).map(|i| &keys[i]), keys.get(next)) {
            (Some(from), Some(to)) => between(from, to, offset),
            (Some(last), None) => Ok(last.value),
            (None, Some(first)) => Ok(first.value),
            (None, None) => unreachable!("Keys::new refuse une liste vide"),
        }
    }
}

/// La valeur à `offset`, strictement après `from` et avant `to`.
fn between<const MIN: i32, const MAX: i32>(
    from: &Keyframe<MIN, MAX>,
    to: &Keyframe<MIN, MAX>,
    offset: Timecode,
) -> Result<Level<MIN, MAX>, Error> {
    let done = offset.checked_sub(from.at)?;
    let span = to.at.checked_sub(from.at)?;
    // `0 ≤ done < span` : chaque produit tient en 2¹¹¹, sous `i128`.
    let progress = i128::from(done.num()) * i128::from(span.den().get()) * STEPS
        / (i128::from(span.num()) * i128::from(done.den().get()));
    let eased = match from.ease {
        Ease::Linear => progress,
        Ease::Ease => progress * progress * (3 * STEPS - 2 * progress) / (STEPS * STEPS),
    };
    let (start, end) = (i128::from(from.value.value()), i128::from(to.value.value()));
    let value = start + rounded((end - start) * eased, STEPS);
    // Entre deux valeurs bornées : la valeur l'est aussi.
    Ok(Level::saturating(i32::try_from(value).unwrap_or(MAX)))
}

/// `num ÷ den` arrondi au plus proche, la moitié loin de zéro ; `den > 0`.
fn rounded(num: i128, den: i128) -> i128 {
    let half = den / 2;
    if num < 0 {
        (num - half) / den
    } else {
        (num + half) / den
    }
}
