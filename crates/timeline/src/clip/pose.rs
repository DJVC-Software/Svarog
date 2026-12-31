//! L'image d'un clip transformée à un instant (SV-396) : où elle se pose
//! dans le cadre, à quelle taille, tournée de combien, à quelle opacité,
//! et ce qui en est recadré — l'inspecteur de Premiere, Resolve ou de
//! `CapCut`.
//!
//! **Des entiers bornés, aucun flottant** ([`Level`]) : le décalage en
//! pixels du cadre de la timeline, le reste en centièmes ou en degrés. Le
//! rendu les traduit en expressions que ffmpeg calcule lui-même.
//!
//! **Le recadrage est en centièmes de l'image, non du cadre** : le clip
//! ramené au cadre de la timeline (sans déformer) perd la part nommée de
//! chaque bord, et cette part devient transparente sans que l'image ne
//! bouge, comme dans Premiere. Deux bords opposés dont la somme passe 100
//! ne laissent rien : ce n'est pas une contradiction, c'est une image vide.
//!
//! Une pose est ce que la [`Transform`](super::Transform) d'un clip vaut
//! à un instant : fixe, elle vaut la même partout ; animée par des images
//! clés (SV-422), elle varie.

use crate::level::Level;

/// Ce qu'on fait de l'image d'un clip à un instant, du recadrage à
/// l'opacité.
///
/// ```
/// use svarog_timeline::{Level, Pose};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut corner = Pose::IDENTITY;
/// assert!(corner.is_identity());
/// corner.scale = Level::new(50)?;
/// corner.x = Level::new(480)?;
/// assert!(!corner.is_identity());
/// assert!(Pose::IDENTITY.opacity == Level::new(100)?);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pose {
    /// Décalage du centre vers la droite, en pixels du cadre de la timeline.
    pub x: Level<-16384, 16384>,
    /// Décalage du centre vers le bas, en pixels du cadre de la timeline.
    pub y: Level<-16384, 16384>,
    /// Taille, en centièmes de l'image ramenée au cadre : `100` telle quelle.
    pub scale: Level<1, 1000>,
    /// Rotation autour du centre de l'image, en degrés, sens horaire.
    pub rotation: Level<-360, 360>,
    /// Opacité, en centièmes : `0` transparente, `100` opaque.
    pub opacity: Level<0, 100>,
    /// Part de l'image ôtée en haut, en centièmes de sa hauteur.
    pub crop_top: Level<0, 100>,
    /// Part ôtée en bas, en centièmes de sa hauteur.
    pub crop_bottom: Level<0, 100>,
    /// Part ôtée à gauche, en centièmes de sa largeur.
    pub crop_left: Level<0, 100>,
    /// Part ôtée à droite, en centièmes de sa largeur.
    pub crop_right: Level<0, 100>,
}

/// Les bornes sont des constantes du type : chaque valeur ci-dessous y
/// tient, et `unreachable!` ne peut être atteint.
pub(super) const fn level<const MIN: i32, const MAX: i32>(value: i32) -> Level<MIN, MAX> {
    match Level::new(value) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}

impl Pose {
    /// L'image ramenée au cadre, centrée, entière et opaque : celle d'avant
    /// SV-396.
    pub const IDENTITY: Self = Self {
        x: level(0),
        y: level(0),
        scale: level(100),
        rotation: level(0),
        opacity: level(100),
        crop_top: level(0),
        crop_bottom: level(0),
        crop_left: level(0),
        crop_right: level(0),
    };

    /// Vrai pour l'image telle quelle.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self::IDENTITY
    }
}
