//! Ce qu'on fait de l'image d'un clip pendant qu'il joue (SV-396), chaque
//! réglage fixe ou animé par des images clés (SV-422).
//!
//! **Le neutre ne s'écrit pas** : un clip qui n'est pas transformé s'écrit
//! comme avant SV-396, et un fichier d'avant se relit neutre. Une
//! transformation se garde entière, chaque membre écrit, pour qu'on la
//! lise d'un coup d'œil ; un membre fixe reste l'entier d'avant SV-422.

use serde::{Deserialize, Serialize};

use super::blend::Blend;
use super::pose::{Pose, level};
use crate::animated::Animated;
use crate::error::Error;
use crate::timecode::Timecode;

/// La transformation de l'image d'un clip : une [`Pose`] à chaque instant.
///
/// ```
/// use svarog_timeline::{Animated, Level, Pose, Timecode, Transform};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let mut corner = Transform::IDENTITY;
/// assert!(corner.is_identity());
/// corner.scale = Animated::Fixed(Level::new(50)?);
/// assert_eq!(corner.pose().map(|pose| pose.scale.value()), Some(50));
/// let read: Transform = serde_json::from_str(
///     r#"{"opacity": {"keys": [{"at": "0/1", "value": 0}, {"at": "2/1", "value": 100}]}}"#,
/// )?;
/// assert!(read.is_animated());
/// assert_eq!(read.at(Timecode::new(1, 1)?)?.opacity.value(), 50);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Transform {
    /// Décalage du centre vers la droite, en pixels du cadre de la timeline.
    pub x: Animated<-16384, 16384>,
    /// Décalage du centre vers le bas, en pixels du cadre de la timeline.
    pub y: Animated<-16384, 16384>,
    /// Taille, en centièmes de l'image ramenée au cadre : `100` telle quelle.
    pub scale: Animated<1, 1000>,
    /// Rotation autour du centre de l'image, en degrés, sens horaire.
    pub rotation: Animated<-360, 360>,
    /// Opacité, en centièmes : `0` transparente, `100` opaque.
    pub opacity: Animated<0, 100>,
    /// Part de l'image ôtée en haut, en centièmes de sa hauteur.
    pub crop_top: Animated<0, 100>,
    /// Part ôtée en bas, en centièmes de sa hauteur.
    pub crop_bottom: Animated<0, 100>,
    /// Part ôtée à gauche, en centièmes de sa largeur.
    pub crop_left: Animated<0, 100>,
    /// Part ôtée à droite, en centièmes de sa largeur.
    pub crop_right: Animated<0, 100>,
    /// Comment l'image se mêle à ce qu'elle recouvre (SV-521), l'opacité
    /// dosant le mélange ; normale, elle ne s'écrit pas.
    #[serde(skip_serializing_if = "Blend::is_normal")]
    pub blend: Blend,
}

impl Transform {
    /// L'image ramenée au cadre, centrée, entière et opaque, tout le long
    /// du clip : celle d'avant SV-396.
    pub const IDENTITY: Self = Self {
        x: Animated::Fixed(level(0)),
        y: Animated::Fixed(level(0)),
        scale: Animated::Fixed(level(100)),
        rotation: Animated::Fixed(level(0)),
        opacity: Animated::Fixed(level(100)),
        crop_top: Animated::Fixed(level(0)),
        crop_bottom: Animated::Fixed(level(0)),
        crop_left: Animated::Fixed(level(0)),
        crop_right: Animated::Fixed(level(0)),
        blend: Blend::Normal,
    };

    /// Vrai pour l'image telle quelle tout le long du clip.
    ///
    /// Par référence : `serde` l'appelle ainsi pour taire le champ d'un
    /// clip qui n'est pas transformé.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Vrai si un membre au moins a des images clés.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        self.pose().is_none()
    }

    /// La pose de tout le clip, si aucun membre n'est animé.
    #[must_use]
    pub const fn pose(&self) -> Option<Pose> {
        let (Some(x), Some(y), Some(scale), Some(rotation), Some(opacity)) = (
            self.x.fixed(),
            self.y.fixed(),
            self.scale.fixed(),
            self.rotation.fixed(),
            self.opacity.fixed(),
        ) else {
            return None;
        };
        let (Some(crop_top), Some(crop_bottom), Some(crop_left), Some(crop_right)) = (
            self.crop_top.fixed(),
            self.crop_bottom.fixed(),
            self.crop_left.fixed(),
            self.crop_right.fixed(),
        ) else {
            return None;
        };
        Some(Pose {
            x,
            y,
            scale,
            rotation,
            opacity,
            crop_top,
            crop_bottom,
            crop_left,
            crop_right,
        })
    }

    /// La pose à `offset`, instant depuis le début du clip.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'écart à une image clé sort de l'étendue de
    /// [`Timecode`].
    pub fn at(&self, offset: Timecode) -> Result<Pose, Error> {
        Ok(Pose {
            x: self.x.at(offset)?,
            y: self.y.at(offset)?,
            scale: self.scale.at(offset)?,
            rotation: self.rotation.at(offset)?,
            opacity: self.opacity.at(offset)?,
            crop_top: self.crop_top.at(offset)?,
            crop_bottom: self.crop_bottom.at(offset)?,
            crop_left: self.crop_left.at(offset)?,
            crop_right: self.crop_right.at(offset)?,
        })
    }
}

impl Transform {
    /// Chaque image clé passée par `clock` : le début rogné ou la vitesse
    /// changée (`animated/cut.rs`).
    pub(crate) fn retimed(
        &self,
        clock: &impl Fn(Timecode) -> Result<Timecode, Error>,
    ) -> Result<Self, Error> {
        Ok(Self {
            x: self.x.retimed(clock)?,
            y: self.y.retimed(clock)?,
            scale: self.scale.retimed(clock)?,
            rotation: self.rotation.retimed(clock)?,
            opacity: self.opacity.retimed(clock)?,
            crop_top: self.crop_top.retimed(clock)?,
            crop_bottom: self.crop_bottom.retimed(clock)?,
            crop_left: self.crop_left.retimed(clock)?,
            crop_right: self.crop_right.retimed(clock)?,
            blend: self.blend,
        })
    }

    /// Les transformations des deux moitiés d'un clip coupé à `cut`,
    /// instant du clip.
    pub(crate) fn split(&self, cut: Timecode) -> Result<(Self, Self), Error> {
        let (x, x_right) = self.x.split(cut)?;
        let (y, y_right) = self.y.split(cut)?;
        let (scale, scale_right) = self.scale.split(cut)?;
        let (rotation, rotation_right) = self.rotation.split(cut)?;
        let (opacity, opacity_right) = self.opacity.split(cut)?;
        let (crop_top, top_right) = self.crop_top.split(cut)?;
        let (crop_bottom, bottom_right) = self.crop_bottom.split(cut)?;
        let (crop_left, left_right) = self.crop_left.split(cut)?;
        let (crop_right, right_right) = self.crop_right.split(cut)?;
        let left = Self {
            x,
            y,
            scale,
            rotation,
            opacity,
            crop_top,
            crop_bottom,
            crop_left,
            crop_right,
            blend: self.blend,
        };
        let right = Self {
            x: x_right,
            y: y_right,
            scale: scale_right,
            rotation: rotation_right,
            opacity: opacity_right,
            crop_top: top_right,
            crop_bottom: bottom_right,
            crop_left: left_right,
            crop_right: right_right,
            blend: self.blend,
        };
        Ok((left, right))
    }
}

impl From<Pose> for Transform {
    fn from(pose: Pose) -> Self {
        Self {
            x: Animated::Fixed(pose.x),
            y: Animated::Fixed(pose.y),
            scale: Animated::Fixed(pose.scale),
            rotation: Animated::Fixed(pose.rotation),
            opacity: Animated::Fixed(pose.opacity),
            crop_top: Animated::Fixed(pose.crop_top),
            crop_bottom: Animated::Fixed(pose.crop_bottom),
            crop_left: Animated::Fixed(pose.crop_left),
            crop_right: Animated::Fixed(pose.crop_right),
            blend: Blend::Normal,
        }
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_reads_its_missing_members_as_neutral() -> Result<(), serde_json::Error> {
        let read: Transform = serde_json::from_str(r#"{"opacity": 40}"#)?;
        assert_eq!(
            read.opacity.fixed().map(crate::level::Level::value),
            Some(40)
        );
        assert_eq!(
            Transform {
                opacity: read.opacity.clone(),
                ..Transform::IDENTITY
            },
            read
        );
        Ok(())
    }

    #[test]
    fn a_transform_beyond_its_bounds_is_refused_by_the_reader() {
        for text in [
            r#"{"scale": 0}"#,
            r#"{"crop_left": 101}"#,
            r#"{"turn": 1}"#,
            r#"{"x": {"keys": []}}"#,
            r#"{"x": {"keys": [{"at": "1/1", "value": 0}, {"at": "1/1", "value": 3}]}}"#,
            r#"{"opacity": {"keys": [{"at": "0/1", "value": 101}]}}"#,
            r#"{"opacity": {"keys": [{"at": "0/1", "value": 1}], "spin": 1}}"#,
        ] {
            assert!(serde_json::from_str::<Transform>(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_blend_mode_is_written_only_when_it_is_not_normal() -> Result<(), serde_json::Error> {
        let screened = Transform {
            blend: Blend::Screen,
            ..Transform::IDENTITY
        };
        assert!(!screened.is_identity());
        assert!(serde_json::to_string(&screened)?.ends_with(r#","blend":"screen"}"#));
        assert!(!serde_json::to_string(&Transform::IDENTITY)?.contains("blend"));
        Ok(())
    }

    #[test]
    fn a_fixed_transform_is_written_as_before_keyframes() -> Result<(), Box<dyn std::error::Error>>
    {
        let text = r#"{"x":-12,"y":0,"scale":100,"rotation":0,"opacity":40,"crop_top":0,"crop_bottom":0,"crop_left":0,"crop_right":0}"#;
        let read: Transform = serde_json::from_str(text)?;
        assert!(!read.is_animated());
        assert_eq!(serde_json::to_string(&read)?, text);
        Ok(())
    }
}
