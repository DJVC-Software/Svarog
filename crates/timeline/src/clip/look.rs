//! Un réglage de l'image d'un clip : sa transformation (SV-396), sa
//! couleur (SV-397), ses mouvements de caméra (SV-431), ses effets (SV-446) ou son
//! sens (SV-428), ses effets d'extension (SV-510), chacun écrit
//! entier, en un pas.

use crate::clip::{
    Clip, ColorGrade, ExtensionEffect, Motion, Stabilization, Transform, VideoEffects,
};

/// Ce qu'un réglage de l'image d'un clip écrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Look {
    /// La transformation entière.
    Transform(Transform),
    /// La correction de couleur entière.
    Color(ColorGrade),
    /// Les mouvements de caméra entiers.
    Motion(Motion),
    /// Les effets de l'image entiers (SV-446).
    VideoEffects(VideoEffects),
    /// Le sens de lecture (SV-428) : à l'envers ou non.
    Reverse(bool),
    /// Les effets d'extension entiers, dans leur ordre (SV-510).
    Extensions(Vec<ExtensionEffect>),
    /// La stabilisation entière (SV-522).
    Stabilization(Stabilization),
}

impl Look {
    /// Le réglage de même nature que porte `clip` : ce qu'il faut lui
    /// rendre pour défaire celui-ci.
    pub(crate) fn read(&self, clip: &Clip) -> Self {
        match self {
            Self::Transform(_) => Self::Transform(clip.transform.clone()),
            Self::Color(_) => Self::Color(clip.color),
            Self::Motion(_) => Self::Motion(clip.motion.clone()),
            Self::VideoEffects(_) => Self::VideoEffects(clip.video_effects.clone()),
            Self::Reverse(_) => Self::Reverse(clip.reverse),
            Self::Extensions(_) => Self::Extensions(clip.extension_effects.clone()),
            Self::Stabilization(_) => Self::Stabilization(clip.stabilization),
        }
    }

    /// `clip` avec ce réglage écrit, le reste tel quel.
    pub(crate) fn applied(self, clip: Clip) -> Clip {
        match self {
            Self::Transform(transform) => Clip { transform, ..clip },
            Self::Color(color) => Clip { color, ..clip },
            Self::Motion(motion) => Clip { motion, ..clip },
            Self::VideoEffects(video_effects) => Clip {
                video_effects,
                ..clip
            },
            Self::Reverse(reverse) => Clip { reverse, ..clip },
            Self::Extensions(extension_effects) => Clip {
                extension_effects,
                ..clip
            },
            Self::Stabilization(stabilization) => Clip {
                stabilization,
                ..clip
            },
        }
    }
}
