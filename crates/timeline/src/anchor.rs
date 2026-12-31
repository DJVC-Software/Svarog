//! Ancre d'un calque texte : le point du bloc de texte qui se pose sur sa
//! position dans l'image.

use serde::{Deserialize, Serialize};

pub use self::placement::Placement;

mod placement;

/// Point du bloc de texte posé sur
/// [`TextLayer::position`](crate::TextLayer::position).
///
/// Neuf positions : trois lignes (haut, milieu, bas) par trois colonnes
/// (gauche, centre, droite). `Center` en `(1/2, 1/2)` centre un carton dans
/// l'image ; `BottomCenter` en `(1/2, 9/10)` fait un tiers inférieur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Anchor {
    /// Coin haut gauche du bloc.
    TopLeft,
    /// Milieu du bord haut.
    TopCenter,
    /// Coin haut droit.
    TopRight,
    /// Milieu du bord gauche.
    CenterLeft,
    /// Centre du bloc.
    Center,
    /// Milieu du bord droit.
    CenterRight,
    /// Coin bas gauche.
    BottomLeft,
    /// Milieu du bord bas.
    BottomCenter,
    /// Coin bas droit.
    BottomRight,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn every_anchor_round_trips_through_json() -> TestResult {
        let anchors = [
            Anchor::TopLeft,
            Anchor::TopCenter,
            Anchor::TopRight,
            Anchor::CenterLeft,
            Anchor::Center,
            Anchor::CenterRight,
            Anchor::BottomLeft,
            Anchor::BottomCenter,
            Anchor::BottomRight,
        ];
        for anchor in anchors {
            let json = serde_json::to_string(&anchor)?;
            assert_eq!(serde_json::from_str::<Anchor>(&json)?, anchor, "{json}");
        }
        assert_eq!(serde_json::to_string(&Anchor::TopLeft)?, "\"TopLeft\"");
        Ok(())
    }
}
