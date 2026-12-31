//! Un réglage qui varie dans le temps (SV-422) : une valeur fixe, ou des
//! images clés, comme le losange de Premiere, de Resolve ou de `CapCut`.
//!
//! **Une image clé est posée dans le temps du clip** : son instant se
//! compte depuis le début du clip sur la piste, et elle suit le clip qu'on
//! déplace. Entre deux images clés la valeur s'interpole, avant la
//! première et après la dernière elle reste la leur.
//!
//! **Une valeur fixe s'écrit comme avant** : l'entier nu, ce qu'un fichier
//! d'avant SV-422 porte déjà. Une valeur animée s'écrit
//! `{"keys": [{"at": "num/den", "value": …, "ease": "linear"}]}`.
//!
//! **Les images clés sont rangées, à des instants distincts, et il y en a
//! au moins une** : [`Keys::new`] le juge, la lecture d'un fichier aussi.
//! Une liste vide n'est pas une animation, c'est une valeur qu'on n'a pas
//! dite.

use serde::{Deserialize, Serialize};

use crate::level::Level;
use crate::timecode::Timecode;

mod cut;
mod edit;
mod sample;

/// Comment la valeur va d'une image clé à la suivante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    /// À vitesse constante.
    #[default]
    Linear,
    /// Lente au départ et à l'arrivée, vive au milieu : la courbe en S
    /// `3p² − 2p³` des logiciels de montage (« adoucir entrée et sortie »).
    Ease,
}

/// Une valeur à un instant du clip, et la façon d'aller à la suivante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keyframe<const MIN: i32, const MAX: i32> {
    /// Instant de l'image clé, depuis le début du clip sur la piste.
    pub at: Timecode,
    /// La valeur à cet instant.
    pub value: Level<MIN, MAX>,
    /// L'interpolation jusqu'à l'image clé suivante.
    #[serde(default)]
    pub ease: Ease,
}

/// Des images clés rangées par instant, distinctes, au moins une.
///
/// En tranche et non en `Vec` : un clip en porte neuf, et chacune pèse
/// ainsi deux mots au lieu de trois dans chaque clip posé.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Vec<Keyframe<MIN, MAX>>", into = "Vec<Keyframe<MIN, MAX>>")]
pub struct Keys<const MIN: i32, const MAX: i32>(Box<[Keyframe<MIN, MAX>]>);

/// Une liste d'images clés qui ne fait pas une animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeysError {
    /// Aucune image clé.
    #[error("aucune image clé")]
    Empty,
    /// Une image clé n'est pas après la précédente : deux au même instant
    /// se contrediraient, et le désordre se lirait mal.
    #[error("images clés hors d'ordre ou au même instant : {at:?}")]
    Unordered {
        /// L'instant de l'image clé fautive.
        at: Timecode,
    },
}

impl<const MIN: i32, const MAX: i32> Keys<MIN, MAX> {
    /// Les images clés `keys`, jugées.
    ///
    /// # Errors
    ///
    /// [`KeysError::Empty`] sans image clé ; [`KeysError::Unordered`] si
    /// une image clé n'est pas strictement après la précédente.
    pub fn new(keys: Vec<Keyframe<MIN, MAX>>) -> Result<Self, KeysError> {
        if keys.is_empty() {
            return Err(KeysError::Empty);
        }
        if let Some(pair) = keys.windows(2).find(|pair| pair[1].at <= pair[0].at) {
            return Err(KeysError::Unordered { at: pair[1].at });
        }
        Ok(Self(keys.into_boxed_slice()))
    }

    /// Les images clés, dans l'ordre du temps.
    #[must_use]
    pub fn as_slice(&self) -> &[Keyframe<MIN, MAX>] {
        &self.0
    }
}

impl<const MIN: i32, const MAX: i32> TryFrom<Vec<Keyframe<MIN, MAX>>> for Keys<MIN, MAX> {
    type Error = KeysError;

    fn try_from(keys: Vec<Keyframe<MIN, MAX>>) -> Result<Self, KeysError> {
        Self::new(keys)
    }
}

impl<const MIN: i32, const MAX: i32> From<Keys<MIN, MAX>> for Vec<Keyframe<MIN, MAX>> {
    fn from(keys: Keys<MIN, MAX>) -> Self {
        keys.0.into_vec()
    }
}

/// Un réglage entier borné, fixe ou animé.
///
/// ```
/// use svarog_timeline::{Animated, Ease, Keyframe, Keys, Level, Timecode};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
///     Ok(Keyframe { at: Timecode::new(at, 1)?, value: Level::new(value)?, ease: Ease::Linear })
/// };
/// let fade = Animated::Keyed { keys: Keys::new(vec![key(0, 0)?, key(2, 100)?])? };
/// assert_eq!(fade.at(Timecode::new(1, 2)?)?.value(), 25);
/// assert_eq!(fade.at(Timecode::new(5, 1)?)?.value(), 100);
/// let fixed: Animated<0, 100> = serde_json::from_str("40")?;
/// assert_eq!(fixed, Animated::Fixed(Level::new(40)?));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Animated<const MIN: i32, const MAX: i32> {
    /// La même valeur pendant tout le clip.
    Fixed(Level<MIN, MAX>),
    /// Une valeur qui va d'image clé en image clé.
    Keyed {
        /// Les images clés.
        keys: Keys<MIN, MAX>,
    },
}

impl<const MIN: i32, const MAX: i32> Animated<MIN, MAX> {
    /// Les images clés ; aucune pour une valeur fixe.
    #[must_use]
    pub fn keys(&self) -> &[Keyframe<MIN, MAX>] {
        match self {
            Self::Fixed(_) => &[],
            Self::Keyed { keys } => keys.as_slice(),
        }
    }

    /// La valeur fixe ; `None` pour une valeur animée.
    #[must_use]
    pub const fn fixed(&self) -> Option<Level<MIN, MAX>> {
        match self {
            Self::Fixed(value) => Some(*value),
            Self::Keyed { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
