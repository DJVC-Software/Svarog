//! Les placements prêts d'un calque (SV-423) : haut, tiers supérieur,
//! centre, tiers inférieur, bas — une ancre et une position chacun, en
//! plus de l'ancre et de la position libres.
//!
//! Un placement n'est pas rangé dans le calque : c'est un raccourci qui
//! pose l'ancre et la position, et que [`Placement::of`] reconnaît dans
//! un calque déjà posé, pour que la fenêtre montre lequel est actif.
//! Les bords gardent un dixième de l'image, la marge où les plateformes
//! posent leurs propres boutons.

use serde::{Deserialize, Serialize};

use super::Anchor;
use crate::ratio::Ratio;

/// Un placement prêt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Placement {
    /// Le haut du bloc au dixième de la hauteur, centré.
    Top,
    /// Le centre du bloc au tiers de la hauteur.
    UpperThird,
    /// Le centre du bloc au centre de l'image.
    Center,
    /// Le centre du bloc aux deux tiers de la hauteur.
    LowerThird,
    /// Le bas du bloc aux neuf dixièmes de la hauteur, centré.
    Bottom,
}

impl Placement {
    /// Les cinq placements, du haut vers le bas.
    pub const ALL: [Self; 5] = [
        Self::Top,
        Self::UpperThird,
        Self::Center,
        Self::LowerThird,
        Self::Bottom,
    ];

    /// L'ancre et la position, en fractions de la largeur puis de la
    /// hauteur, que ce placement pose.
    #[must_use]
    pub fn place(self) -> (Anchor, (Ratio, Ratio)) {
        let (anchor, (num, den)) = match self {
            Self::Top => (Anchor::TopCenter, (1, 10)),
            Self::UpperThird => (Anchor::Center, (1, 3)),
            Self::Center => (Anchor::Center, (1, 2)),
            Self::LowerThird => (Anchor::Center, (2, 3)),
            Self::Bottom => (Anchor::BottomCenter, (9, 10)),
        };
        (anchor, (Ratio::HALF, fraction(num, den)))
    }

    /// Le placement que `anchor` et `position` forment, s'il en est un.
    #[must_use]
    pub fn of(anchor: Anchor, position: (Ratio, Ratio)) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|placement| placement.place() == (anchor, position))
    }
}

/// `num/den`, que la table ci-dessus écrit sous l'unité et sans zéro.
fn fraction(num: i64, den: u32) -> Ratio {
    // Les fractions de `place` ont un dénominateur non nul et un
    // numérateur positif : `Ratio::new` ne refuse ni l'un ni l'autre.
    Ratio::new(num, den).unwrap_or(Ratio::HALF)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_lower_third_centres_the_block_two_thirds_down() -> TestResult {
        assert_eq!(
            Placement::LowerThird.place(),
            (Anchor::Center, (Ratio::HALF, Ratio::new(2, 3)?))
        );
        Ok(())
    }

    #[test]
    fn the_top_and_the_bottom_keep_a_tenth_of_the_image() -> TestResult {
        assert_eq!(
            Placement::Top.place(),
            (Anchor::TopCenter, (Ratio::HALF, Ratio::new(1, 10)?))
        );
        assert_eq!(
            Placement::Bottom.place(),
            (Anchor::BottomCenter, (Ratio::HALF, Ratio::new(9, 10)?))
        );
        Ok(())
    }

    #[test]
    fn each_placement_is_recognised_from_what_it_places() {
        for placement in Placement::ALL {
            let (anchor, position) = placement.place();
            assert_eq!(Placement::of(anchor, position), Some(placement));
        }
    }

    #[test]
    fn a_free_position_is_no_placement() -> TestResult {
        let free = (Ratio::new(1, 4)?, Ratio::new(3, 4)?);
        assert_eq!(Placement::of(Anchor::Center, free), None);
        Ok(())
    }
}
