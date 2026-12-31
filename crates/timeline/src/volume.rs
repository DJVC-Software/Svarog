//! Le volume d'une piste, en centièmes du niveau de ses médias : `100` les
//! joue tels quels, `0` les tait, `200` double leur amplitude.
//!
//! Un entier et non un gain flottant : la valeur se compare, s'écrit et se
//! relit à l'identique, et l'humain la lit telle qu'il l'a posée.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Le volume d'une piste, de `0` à [`Volume::MAX`].
///
/// ```
/// use svarog_timeline::Volume;
///
/// assert_eq!(Volume::default(), Volume::UNITY);
/// assert_eq!(Volume::new(35).map(Volume::percent), Ok(35));
/// assert!(Volume::new(401).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Volume(u16);

/// Un volume au-delà de [`Volume::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("volume {percent} hors de 0 à {}", Volume::MAX)]
pub struct VolumeError {
    /// Le volume refusé.
    pub percent: u16,
}

impl Volume {
    /// Le plus fort : quatre fois l'amplitude, 12 dB. Au-delà, un média
    /// enregistré trop bas se corrige à la source, et un zéro de trop
    /// sature tout le mélange.
    pub const MAX: u16 = 400;

    /// Les médias tels quels : le volume d'une piste neuve, et celui d'une
    /// piste écrite avant que le volume n'existe.
    pub const UNITY: Self = Self(100);

    /// Le volume de `percent` centièmes.
    ///
    /// # Errors
    ///
    /// [`VolumeError`] au-delà de [`Volume::MAX`].
    pub const fn new(percent: u16) -> Result<Self, VolumeError> {
        if percent > Self::MAX {
            return Err(VolumeError { percent });
        }
        Ok(Self(percent))
    }

    /// Le volume en centièmes.
    #[must_use]
    pub const fn percent(self) -> u16 {
        self.0
    }

    /// Vrai si les médias se jouent tels quels.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'une
    /// piste, dont le fichier reste celui d'avant le volume.
    #[must_use]
    pub const fn is_unity(&self) -> bool {
        self.0 == Self::UNITY.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self::UNITY
    }
}

impl TryFrom<u16> for Volume {
    type Error = VolumeError;

    fn try_from(percent: u16) -> Result<Self, VolumeError> {
        Self::new(percent)
    }
}

impl From<Volume> for u16 {
    fn from(volume: Volume) -> Self {
        volume.0
    }
}

/// Le gain, en décimal : `0.35`, la forme que ffmpeg lit.
impl fmt::Display for Volume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02}", self.0 / 100, self.0 % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_is_written_as_a_gain_of_two_decimals() -> Result<(), VolumeError> {
        for (percent, gain) in [(0, "0.00"), (5, "0.05"), (100, "1.00"), (400, "4.00")] {
            assert_eq!(Volume::new(percent)?.to_string(), gain);
        }
        Ok(())
    }

    #[test]
    fn a_file_cannot_carry_a_volume_above_the_maximum() {
        let refused = serde_json::from_str::<Volume>("401");
        assert!(
            refused.is_err_and(|error| error.to_string().contains("volume 401 hors de 0 à 400"))
        );
    }
}
