//! La stabilisation d'un clip filmé à la main (SV-522) : ce que le
//! monteur règle, jamais le résultat de l'analyse.
//!
//! **Deux passes, deux sortes de réglages.** ffmpeg stabilise en lisant
//! d'abord tout le média (`vidstabdetect`), puis en recalant chaque trame
//! (`vidstabtransform`). La force de l'analyse, [`Shakiness`], décide du
//! fichier que la première écrit : en changer relance l'analyse. Le
//! lissage, les bords et le zoom ne servent qu'à la seconde : ils se
//! règlent sans rien relancer.
//!
//! **Des entiers bornés** ([`Level`]), comme les effets de l'image : le
//! domaine ne porte aucun flottant.
//!
//! **Éteinte et neutre, elle ne s'écrit pas** ; éteinte après réglage,
//! elle s'écrit, pour qu'une case décochée puis recochée retrouve ses
//! réglages.

use serde::{Deserialize, Serialize};

use crate::level::Level;

/// La force de l'analyse : `1` pour un tremblement léger, `10` pour une
/// caméra qui secoue fort.
pub type Shakiness = Level<1, 10>;

/// Le lissage : combien de trames de part et d'autre la caméra stabilisée
/// suit en moyenne ; plus il y en a, plus elle est posée.
pub type Smoothing = Level<1, 60>;

/// Ce qu'on voit là où l'image recalée ne couvre plus le cadre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Edges {
    /// Du noir.
    Black,
    /// L'image précédente, qui reste en place.
    Keep,
}

/// La stabilisation d'un clip.
///
/// ```
/// use svarog_timeline::{Edges, Level, Stabilization};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut steady = Stabilization::OFF;
/// assert!(steady.is_off());
/// steady.enabled = true;
/// steady.shakiness = Level::new(8)?;
/// assert!(!steady.is_off());
/// assert_eq!(steady.edges, Edges::Black);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Stabilization {
    /// Vrai pour stabiliser le clip.
    pub enabled: bool,
    /// La force de l'analyse, de `1` à `10` : la changer relance
    /// l'analyse.
    pub shakiness: Shakiness,
    /// Le lissage, en trames de part et d'autre, de `1` à `60`.
    pub smoothing: Smoothing,
    /// Ce qui remplit les bords découverts.
    pub edges: Edges,
    /// Vrai pour zoomer juste assez pour cacher les bords découverts.
    pub zoom: bool,
}

/// Les bornes sont des constantes du type, et `value` y tient :
/// `unreachable!` ne peut être atteint.
const fn level<const MIN: i32, const MAX: i32>(value: i32) -> Level<MIN, MAX> {
    match Level::new(value) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}

impl Stabilization {
    /// Éteinte, aux réglages de départ de ffmpeg : un tremblement moyen,
    /// une demi-seconde de lissage à 25 i/s de chaque côté, des bords
    /// noirs, le zoom qui les cache.
    pub const OFF: Self = Self {
        enabled: false,
        shakiness: level(5),
        smoothing: level(15),
        edges: Edges::Black,
        zoom: true,
    };

    /// Vrai pour une stabilisation éteinte aux réglages de départ : ce
    /// qui ne s'écrit pas.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ.
    #[must_use]
    pub fn is_off(&self) -> bool {
        *self == Self::OFF
    }
}

impl Default for Stabilization {
    fn default() -> Self {
        Self::OFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stabilization_reads_its_missing_members_as_the_defaults() -> Result<(), serde_json::Error>
    {
        let read: Stabilization = serde_json::from_str(r#"{"enabled": true}"#)?;
        assert_eq!(
            read,
            Stabilization {
                enabled: true,
                ..Stabilization::OFF
            }
        );
        Ok(())
    }

    #[test]
    fn a_stabilization_beyond_its_bounds_is_refused_by_the_reader() {
        for text in [
            r#"{"shakiness": 0}"#,
            r#"{"shakiness": 11}"#,
            r#"{"smoothing": 61}"#,
            r#"{"edges": "mirror"}"#,
        ] {
            assert!(
                serde_json::from_str::<Stabilization>(text).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn edges_are_written_in_snake_case() -> Result<(), serde_json::Error> {
        assert_eq!(serde_json::to_string(&Edges::Keep)?, r#""keep""#);
        Ok(())
    }
}
