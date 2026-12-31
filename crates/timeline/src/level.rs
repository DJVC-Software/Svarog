//! Un réglage entier borné : l'échelle, l'opacité ou le recadrage d'un
//! clip (SV-396), chacun dans ses bornes.
//!
//! Un entier et non un flottant, comme le volume : la valeur se compare,
//! s'écrit et se relit à l'identique, et l'humain la lit telle qu'il l'a
//! posée. Les bornes sont dans le type : une valeur construite est une
//! valeur valide, qu'elle vienne d'un appel ou d'un fichier.

use serde::{Deserialize, Serialize};

/// Un entier de `MIN` à `MAX`, bornes comprises.
///
/// ```
/// use svarog_timeline::Level;
///
/// assert_eq!(Level::<0, 100>::new(35).map(Level::value), Ok(35));
/// assert!(Level::<0, 100>::new(101).is_err());
/// assert!(Level::<-360, 360>::new(-361).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "i32", into = "i32")]
pub struct Level<const MIN: i32, const MAX: i32>(i32);

/// Une valeur hors de ses bornes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{value} hors de {min} à {max}")]
pub struct LevelError {
    /// La valeur refusée.
    pub value: i32,
    /// La plus petite admise.
    pub min: i32,
    /// La plus grande admise.
    pub max: i32,
}

impl<const MIN: i32, const MAX: i32> Level<MIN, MAX> {
    /// La valeur `value`.
    ///
    /// # Errors
    ///
    /// [`LevelError`] hors de `MIN` à `MAX`.
    pub const fn new(value: i32) -> Result<Self, LevelError> {
        if value < MIN || value > MAX {
            return Err(LevelError {
                value,
                min: MIN,
                max: MAX,
            });
        }
        Ok(Self(value))
    }

    /// `value` ramenée dans ses bornes : pour une valeur calculée entre
    /// deux valeurs déjà bornées (SV-422), qui y est donc déjà.
    #[must_use]
    pub(crate) const fn saturating(value: i32) -> Self {
        if value < MIN {
            Self(MIN)
        } else if value > MAX {
            Self(MAX)
        } else {
            Self(value)
        }
    }

    /// La valeur.
    #[must_use]
    pub const fn value(self) -> i32 {
        self.0
    }
}

impl<const MIN: i32, const MAX: i32> TryFrom<i32> for Level<MIN, MAX> {
    type Error = LevelError;

    fn try_from(value: i32) -> Result<Self, LevelError> {
        Self::new(value)
    }
}

impl<const MIN: i32, const MAX: i32> From<Level<MIN, MAX>> for i32 {
    fn from(level: Level<MIN, MAX>) -> Self {
        level.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_bounds_are_admitted() {
        assert_eq!(Level::<1, 1000>::new(1).map(Level::value), Ok(1));
        assert_eq!(Level::<1, 1000>::new(1000).map(Level::value), Ok(1000));
    }

    #[test]
    fn a_file_cannot_carry_a_value_beyond_its_bounds() {
        let refused = serde_json::from_str::<Level<0, 100>>("101");
        assert!(refused.is_err_and(|error| error.to_string().contains("101 hors de 0 à 100")));
        let read = serde_json::from_str::<Level<-360, 360>>("-90");
        assert_eq!(read.ok().map(Level::value), Some(-90));
    }
}
