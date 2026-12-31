//! Le masque d'un clip (SV-447) : un rectangle ou une ellipse hors duquel
//! l'image devient transparente, et laisse voir les pistes du dessous —
//! une caméra en médaillon, un écran découpé.
//!
//! **Le masque se place dans l'image du clip**, en centièmes de sa largeur
//! et de sa hauteur : il suit le clip qu'on déplace ou met à l'échelle,
//! comme dans Premiere. Son centre, sa taille et son contour adouci
//! s'animent par images clés (SV-422), comme l'opacité, et suivent
//! l'image quand on coupe, rogne ou accélère.
//!
//! **Le contour adouci se compte vers l'intérieur** : à `0` le bord est
//! franc ; à `100` l'image s'efface depuis le centre jusqu'au bord.
//! L'inversion garde le dehors et ôte le dedans.

use serde::{Deserialize, Serialize};

use crate::animated::Animated;
use crate::clip::pose::level;
use crate::error::Error;
use crate::timecode::Timecode;

/// Une mesure du masque, en centièmes de l'image.
pub type Share = Animated<0, 100>;

/// La forme d'un masque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Shape {
    /// Un rectangle droit.
    Rectangle,
    /// Une ellipse inscrite dans le même rectangle.
    Ellipse,
}

/// Le masque d'un clip.
///
/// ```
/// use svarog_timeline::{Mask, Shape};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mask: Mask = serde_json::from_str(r#"{"shape": "ellipse", "width": 40}"#)?;
/// assert_eq!(mask, Mask { width: mask.width.clone(), ..Mask::centered(Shape::Ellipse) });
/// assert_eq!(serde_json::to_string(&mask)?, r#"{"shape":"ellipse","width":40}"#);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Mask {
    /// Rectangle ou ellipse.
    pub shape: Shape,
    /// Le centre, en centièmes de la largeur depuis la gauche ; `50`.
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub x: Share,
    /// Le centre, en centièmes de la hauteur depuis le haut ; `50`.
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub y: Share,
    /// La largeur, en centièmes de celle de l'image ; `50`.
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub width: Share,
    /// La hauteur, en centièmes de celle de l'image ; `50`.
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub height: Share,
    /// Le contour adouci, en centièmes de la demi-taille ; `0`, franc.
    #[serde(default = "sharp", skip_serializing_if = "is_sharp")]
    pub feather: Share,
    /// Vrai pour garder le dehors du masque et ôter le dedans.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invert: bool,
}

/// La moitié de l'image, tout le long.
const HALF: Share = Animated::Fixed(level(50));

/// Un bord franc, tout le long.
const SHARP: Share = Animated::Fixed(level(0));

impl Mask {
    /// Un masque `shape` au centre de l'image, de la moitié de sa taille,
    /// au bord franc : celui que la fenêtre pose d'un clic.
    #[must_use]
    pub const fn centered(shape: Shape) -> Self {
        Self {
            shape,
            x: HALF,
            y: HALF,
            width: HALF,
            height: HALF,
            feather: SHARP,
            invert: false,
        }
    }

    /// Les cinq mesures, dans l'ordre de l'inspecteur : centre, taille,
    /// contour.
    #[must_use]
    pub const fn shares(&self) -> [&Share; 5] {
        [&self.x, &self.y, &self.width, &self.height, &self.feather]
    }

    /// Chaque mesure passée par `each`.
    pub(crate) fn mapped(
        &self,
        each: impl Fn(&Share) -> Result<Share, Error>,
    ) -> Result<Self, Error> {
        Ok(Self {
            x: each(&self.x)?,
            y: each(&self.y)?,
            width: each(&self.width)?,
            height: each(&self.height)?,
            feather: each(&self.feather)?,
            ..*self
        })
    }

    /// Les instants de toutes les images clés du masque, une fois chacun.
    #[must_use]
    pub fn key_instants(&self) -> Vec<Timecode> {
        let mut instants: Vec<Timecode> = self
            .shares()
            .iter()
            .flat_map(|share| share.keys().iter().map(|key| key.at))
            .collect();
        instants.sort();
        instants.dedup();
        instants
    }
}

/// Le centre ou la taille d'un masque qui ne le dit pas.
const fn half() -> Share {
    HALF
}

/// Vrai pour la moitié tout le long ; par référence, comme `serde`
/// l'appelle.
fn is_half(share: &Share) -> bool {
    *share == HALF
}

/// Le contour d'un masque qui ne le dit pas.
const fn sharp() -> Share {
    SHARP
}

/// Vrai pour un bord franc tout le long.
fn is_sharp(share: &Share) -> bool {
    *share == SHARP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated::{Ease, Keyframe, Keys};
    use crate::level::Level;

    #[test]
    fn a_mask_refuses_an_unknown_shape() {
        let read = serde_json::from_str::<Mask>(r#"{"shape": "star"}"#);
        assert!(read.is_err());
    }

    #[test]
    fn an_inverted_mask_writes_its_inversion() -> Result<(), serde_json::Error> {
        let mask = Mask {
            invert: true,
            ..Mask::centered(Shape::Rectangle)
        };
        let written = serde_json::to_string(&mask)?;
        assert_eq!(written, r#"{"shape":"rectangle","invert":true}"#);
        Ok(())
    }

    #[test]
    fn the_key_instants_of_every_share_are_gathered_once() -> Result<(), Box<dyn std::error::Error>>
    {
        let key = |at| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
            Ok(Keyframe {
                at: Timecode::new(at, 1)?,
                value: Level::new(20)?,
                ease: Ease::Linear,
            })
        };
        let mut mask = Mask::centered(Shape::Ellipse);
        mask.x = Animated::Keyed {
            keys: Keys::new(vec![key(0)?, key(2)?])?,
        };
        mask.feather = Animated::Keyed {
            keys: Keys::new(vec![key(2)?, key(3)?])?,
        };
        let seconds: Vec<i64> = mask.key_instants().iter().map(|at| at.num()).collect();
        assert_eq!(seconds, [0, 2, 3]);
        Ok(())
    }
}
