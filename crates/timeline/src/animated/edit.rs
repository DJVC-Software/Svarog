//! Poser, changer et retirer une image clé à un instant du clip : les
//! gestes du losange de l'inspecteur (SV-422).
//!
//! **Régler une valeur animée écrit l'image clé de l'instant** : celle qui
//! y est change de valeur et garde son interpolation, sinon une nouvelle
//! s'y pose. Une valeur fixe reste fixe et prend la valeur.
//!
//! **Le losange bascule** : une valeur fixe devient animée d'une image clé
//! à sa valeur ; une image clé à l'instant s'en va, et la dernière rend la
//! valeur fixe, à la sienne ; ailleurs, une image clé se pose à la valeur
//! que la courbe y avait, et l'image ne change pas.

use crate::error::Error;
use crate::level::Level;
use crate::timecode::Timecode;

use super::{Animated, Ease, Keyframe, Keys};

impl<const MIN: i32, const MAX: i32> Animated<MIN, MAX> {
    /// La même valeur, qui vaut `value` à `offset` : fixe, toute entière ;
    /// animée, par l'image clé de cet instant.
    #[must_use]
    pub fn set_at(&self, offset: Timecode, value: Level<MIN, MAX>) -> Self {
        let Self::Keyed { keys } = self else {
            return Self::Fixed(value);
        };
        let mut keys = keys.as_slice().to_vec();
        if let Some(key) = keys.iter_mut().find(|key| key.at == offset) {
            key.value = value;
        } else {
            let rank = keys.partition_point(|key| key.at < offset);
            let key = Keyframe {
                at: offset,
                value,
                ease: Ease::Linear,
            };
            keys.insert(rank, key);
        }
        Self::Keyed {
            keys: Keys(keys.into_boxed_slice()),
        }
    }

    /// La même valeur, l'image clé de `offset` posée si elle n'y était pas,
    /// retirée si elle y était.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la valeur à `offset` ne se calcule pas.
    pub fn toggled_at(&self, offset: Timecode) -> Result<Self, Error> {
        let keys = match self {
            Self::Fixed(value) => {
                let key = Keyframe {
                    at: offset,
                    value: *value,
                    ease: Ease::Linear,
                };
                let keys = Keys(vec![key].into_boxed_slice());
                return Ok(Self::Keyed { keys });
            }
            Self::Keyed { keys } => keys,
        };
        let Some(rank) = keys.as_slice().iter().position(|key| key.at == offset) else {
            return Ok(self.set_at(offset, self.at(offset)?));
        };
        let mut kept = keys.as_slice().to_vec();
        let gone = kept.remove(rank);
        if kept.is_empty() {
            return Ok(Self::Fixed(gone.value));
        }
        Ok(Self::Keyed {
            keys: Keys(kept.into_boxed_slice()),
        })
    }
}
