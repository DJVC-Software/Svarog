//! La couleur d'un clip corrigée (SV-397) : luminosité, contraste,
//! saturation, gamma et température, la correction de base de Premiere,
//! Resolve ou `CapCut`.
//!
//! **Des entiers bornés** ([`Level`]), comme la transformation (SV-396) :
//! centièmes pour les rapports, kelvins pour la température. Le rendu les
//! traduit en options de `eq` et de `colortemperature`, dont les bornes
//! sont celles-ci.
//!
//! **Le neutre ne s'écrit pas**, et une correction s'écrit entière.

use serde::{Deserialize, Serialize};

use crate::level::Level;

/// La correction de couleur de l'image d'un clip.
///
/// ```
/// use svarog_timeline::{ColorGrade, Level};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut warm = ColorGrade::NEUTRAL;
/// assert!(warm.is_neutral());
/// warm.temperature = Level::new(4500)?;
/// assert!(!warm.is_neutral());
/// assert!(Level::<1000, 40_000>::new(500).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ColorGrade {
    /// Luminosité ajoutée, en centièmes de l'échelle : `0` telle quelle,
    /// `100` tout blanc, `-100` tout noir.
    pub brightness: Level<-100, 100>,
    /// Contraste, en centièmes : `100` tel quel, `0` un gris uni.
    pub contrast: Level<0, 200>,
    /// Saturation, en centièmes : `100` telle quelle, `0` en gris.
    pub saturation: Level<0, 300>,
    /// Gamma, en centièmes : `100` tel quel, au-dessus les tons moyens
    /// s'éclaircissent.
    pub gamma: Level<10, 1000>,
    /// Température de la lumière, en kelvins : `6500` telle quelle, moins
    /// réchauffe, plus refroidit.
    pub temperature: Level<1000, 40_000>,
}

/// Les bornes sont des constantes du type : chaque valeur ci-dessous y
/// tient, et `unreachable!` ne peut être atteint.
const fn level<const MIN: i32, const MAX: i32>(value: i32) -> Level<MIN, MAX> {
    match Level::new(value) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}

impl ColorGrade {
    /// L'image telle que le média la donne : celle d'avant SV-397.
    pub const NEUTRAL: Self = Self {
        brightness: level(0),
        contrast: level(100),
        saturation: level(100),
        gamma: level(100),
        temperature: level(6500),
    };

    /// Vrai pour la couleur telle quelle.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'un
    /// clip qui n'est pas corrigé.
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        *self == Self::NEUTRAL
    }
}

impl Default for ColorGrade {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grade_reads_its_missing_members_as_neutral() -> Result<(), serde_json::Error> {
        let read: ColorGrade = serde_json::from_str(r#"{"saturation": 0}"#)?;
        assert_eq!(read.saturation.value(), 0);
        let expected = ColorGrade {
            saturation: read.saturation,
            ..ColorGrade::NEUTRAL
        };
        assert_eq!(read, expected);
        Ok(())
    }

    #[test]
    fn a_grade_beyond_its_bounds_is_refused_by_the_reader() {
        for text in [
            r#"{"gamma": 5}"#,
            r#"{"temperature": 40001}"#,
            r#"{"hue": 1}"#,
        ] {
            assert!(serde_json::from_str::<ColorGrade>(text).is_err(), "{text}");
        }
    }
}
