//! Les effets du son d'un clip (SV-414) : l'égaliseur trois bandes, le
//! compresseur, la réduction de bruit et la « voix claire », ce que
//! Premiere (Essential Sound), Resolve (Fairlight) et `CapCut` posent sur
//! un clip.
//!
//! **Des entiers bornés** ([`Level`]), comme la couleur (SV-397) : des
//! décibels entiers pour l'égaliseur, des centièmes de force pour le
//! compresseur et la réduction de bruit. Le rendu les traduit en filtres
//! ffmpeg ; un effet à son neutre n'en ajoute aucun.
//!
//! **Le neutre ne s'écrit pas**, et les effets s'écrivent entiers.

use serde::{Deserialize, Serialize};

use crate::level::Level;

/// Le gain d'une bande de l'égaliseur, en décibels.
pub type Band = Level<-12, 12>;

/// Une force, en centièmes : `0` sans effet, `100` le plus fort.
pub type Strength = Level<0, 100>;

/// Les effets du son d'un clip.
///
/// ```
/// use svarog_timeline::{ClipEffects, Level};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut warmer = ClipEffects::NEUTRAL;
/// assert!(warmer.is_neutral());
/// warmer.low = Level::new(6)?;
/// assert!(!warmer.is_neutral());
/// assert!(Level::<-12, 12>::new(13).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ClipEffects {
    /// Les graves (100 Hz), en décibels : `0` tels quels.
    pub low: Band,
    /// Les médiums (1 kHz), en décibels.
    pub mid: Band,
    /// Les aigus (8 kHz), en décibels.
    pub high: Band,
    /// La force du compresseur : `0` aucun, `100` le plus serré.
    pub compress: Strength,
    /// La force de la réduction de bruit : `0` aucune.
    pub denoise: Strength,
    /// Vrai pour la « voix claire » : les graves sourdes coupées, la
    /// présence de la voix relevée.
    pub clear_voice: bool,
}

/// Les bornes sont des constantes du type : `0` tient dans chacune, et
/// `unreachable!` ne peut être atteint.
const fn zero<const MIN: i32, const MAX: i32>() -> Level<MIN, MAX> {
    match Level::new(0) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}

impl ClipEffects {
    /// Le son tel que le média le donne : celui d'avant SV-414.
    pub const NEUTRAL: Self = Self {
        low: zero(),
        mid: zero(),
        high: zero(),
        compress: zero(),
        denoise: zero(),
        clear_voice: false,
    };

    /// Vrai pour le son tel quel.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'un
    /// clip sans effet.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        *self == Self::NEUTRAL
    }
}

impl Default for ClipEffects {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_read_their_missing_members_as_neutral() -> Result<(), serde_json::Error> {
        let read: ClipEffects = serde_json::from_str(r#"{"denoise": 40}"#)?;
        assert_eq!(read.denoise.value(), 40);
        let expected = ClipEffects {
            denoise: read.denoise,
            ..ClipEffects::NEUTRAL
        };
        assert_eq!(read, expected);
        Ok(())
    }

    #[test]
    fn effects_beyond_their_bounds_are_refused_by_the_reader() {
        for text in [
            r#"{"low": 13}"#,
            r#"{"high": -13}"#,
            r#"{"compress": 101}"#,
            r#"{"denoise": -1}"#,
            r#"{"reverb": 1}"#,
        ] {
            assert!(serde_json::from_str::<ClipEffects>(text).is_err(), "{text}");
        }
    }
}
