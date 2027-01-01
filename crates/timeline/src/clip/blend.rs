//! Le mode de fusion de l'image d'un clip (SV-521) : comment elle se mêle
//! à ce qu'elle recouvre, sur les pistes du dessous.
//!
//! **Les modes sont ceux des logiciels d'image**, écrits sur la couleur
//! du dessous `b` et celle du clip `s`, de 0 à 1, comme dans la norme de
//! composition du W3C : produit `b·s`, écran `b + s − b·s`, éclaircir et
//! assombrir le plus clair et le plus sombre, différence `|b − s|`. La
//! superposition éclaircit ou assombrit selon le dessous ; la lumière
//! douce est la formule « Pegtop » `(1 − 2s)·b² + 2s·b`, le dessous pour
//! base, celle que ffmpeg calcule. L'opacité du clip dose ensuite le
//! mélange entre le dessous et ce résultat.

use serde::{Deserialize, Serialize};

/// Le mode de fusion d'une image sur ce qu'elle recouvre.
///
/// ```
/// use svarog_timeline::Blend;
///
/// # fn main() -> Result<(), serde_json::Error> {
/// assert!(Blend::default().is_normal());
/// let read: Blend = serde_json::from_str(r#""soft_light""#)?;
/// assert_eq!(read, Blend::SoftLight);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Blend {
    /// L'image couvre ce qui est dessous, à son opacité.
    #[default]
    Normal,
    /// Produit : assombrit, le blanc ne change rien.
    Multiply,
    /// Superposition : assombrit le sombre du dessous, éclaircit son
    /// clair, en gardant son contraste.
    Overlay,
    /// Écran : éclaircit, le noir ne change rien.
    Screen,
    /// Éclaircir : le plus clair des deux, couche par couche.
    Lighten,
    /// Assombrir : le plus sombre des deux, couche par couche.
    Darken,
    /// Différence : l'écart des deux, le noir ne change rien.
    Difference,
    /// Lumière douce : une superposition adoucie.
    SoftLight,
}

impl Blend {
    /// Tous les modes, dans l'ordre où l'inspecteur les offre.
    pub const ALL: [Self; 8] = [
        Self::Normal,
        Self::Multiply,
        Self::Overlay,
        Self::Screen,
        Self::Lighten,
        Self::Darken,
        Self::Difference,
        Self::SoftLight,
    ];

    /// Vrai pour le mode normal ; par référence, comme `serde` l'appelle
    /// pour taire le champ.
    #[must_use]
    pub const fn is_normal(&self) -> bool {
        matches!(self, Self::Normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_is_written_in_snake_case() -> Result<(), serde_json::Error> {
        let written: Vec<String> = Blend::ALL
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()?;
        assert_eq!(
            written,
            [
                r#""normal""#,
                r#""multiply""#,
                r#""overlay""#,
                r#""screen""#,
                r#""lighten""#,
                r#""darken""#,
                r#""difference""#,
                r#""soft_light""#,
            ]
        );
        Ok(())
    }

    #[test]
    fn an_unknown_mode_is_refused_by_the_reader() {
        assert!(serde_json::from_str::<Blend>(r#""color_dodge""#).is_err());
    }
}
