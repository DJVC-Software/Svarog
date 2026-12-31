//! Le panoramique d'une piste ou d'un clip (SV-413) : de `-100`, tout à
//! gauche, à `100`, tout à droite, `0` au centre.
//!
//! **Une balance, comme celle de Premiere** : le canal du côté opposé
//! baisse de `|p|` centièmes, l'autre reste plein. Un son stéréo garde
//! donc sa largeur au centre, et un panoramique à `-100` vide le canal
//! droit sans rien ajouter au gauche : rien ne sature à cause de lui.
//!
//! Un entier borné et non un flottant, comme le volume : la valeur se
//! compare, s'écrit et se relit à l'identique.

use serde::{Deserialize, Serialize};

use crate::level::{Level, LevelError};

/// Le panoramique, de `-100` à `100`.
///
/// ```
/// use svarog_timeline::Pan;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// assert!(Pan::default().is_center());
/// assert_eq!(Pan::new(-30)?.gains(), [100, 70]);
/// assert_eq!(Pan::new(100)?.gains(), [0, 100]);
/// assert!(Pan::new(101).is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Pan(Level<-100, 100>);

impl Pan {
    /// Le centre : les deux canaux pleins, ce qu'est toute piste et tout
    /// clip d'avant le panoramique.
    pub const CENTER: Self = match Level::new(0) {
        Ok(level) => Self(level),
        // 0 est entre -100 et 100.
        Err(_) => unreachable!(),
    };

    /// Le panoramique `value`.
    ///
    /// # Errors
    ///
    /// [`LevelError`] hors de `-100` à `100`.
    pub const fn new(value: i32) -> Result<Self, LevelError> {
        match Level::new(value) {
            Ok(level) => Ok(Self(level)),
            Err(refusal) => Err(refusal),
        }
    }

    /// La valeur, de `-100` à `100`.
    #[must_use]
    pub const fn value(self) -> i32 {
        self.0.value()
    }

    /// Vrai au centre.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ.
    #[must_use]
    pub const fn is_center(&self) -> bool {
        self.0.value() == 0
    }

    /// Le gain du canal gauche puis du droit, en centièmes.
    #[must_use]
    pub const fn gains(self) -> [u16; 2] {
        let value = self.0.value().unsigned_abs();
        // `value` est au plus 100 : la soustraction et la conversion
        // tiennent dans un `u16`.
        #[expect(clippy::cast_possible_truncation, reason = "au plus 100")]
        let lowered = (100 - value) as u16;
        if self.0.value() < 0 {
            [100, lowered]
        } else {
            [lowered, 100]
        }
    }
}

impl Default for Pan {
    fn default() -> Self {
        Self::CENTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_center_keeps_both_channels_whole() {
        assert_eq!(Pan::CENTER.gains(), [100, 100]);
        assert_eq!(Pan::CENTER.value(), 0);
    }

    #[test]
    fn a_pan_lowers_only_the_opposite_channel() -> Result<(), LevelError> {
        assert_eq!(Pan::new(-100)?.gains(), [100, 0]);
        assert_eq!(Pan::new(45)?.gains(), [55, 100]);
        Ok(())
    }

    #[test]
    fn both_bounds_are_admitted_and_beyond_is_refused() {
        assert!(Pan::new(-100).is_ok() && Pan::new(100).is_ok());
        assert!(Pan::new(-101).is_err() && Pan::new(101).is_err());
    }

    #[test]
    fn a_file_cannot_carry_a_pan_beyond_its_bounds() {
        let refused = serde_json::from_str::<Pan>("-120");
        assert!(refused.is_err_and(|error| error.to_string().contains("-120 hors de -100 à 100")));
        let read = serde_json::from_str::<Pan>("-40");
        assert_eq!(read.ok().map(Pan::value), Some(-40));
    }
}
