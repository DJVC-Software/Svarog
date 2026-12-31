//! Ce que l'inspecteur fait de l'image d'un clip : sa transformation
//! (SV-396), sa couleur (SV-397) et ses effets (SV-446), chacun écrit entière par un seul
//! `set_clip`, sous les règles de `clip.rs` : un clip nommé par son
//! identifiant, sans garde, et rien sur une piste verrouillée.

use svarog_timeline::{ColorGrade, Motion, Transform, VideoEffects};

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// La transformation `transform` de l'image du clip `clip` (SV-396),
    /// entière ; `None` si la scène ne porte pas ce clip, si sa piste est
    /// verrouillée, ou si le clip l'a déjà.
    #[must_use]
    pub fn transform(scene: &Scene, clip: &ItemId, transform: Transform) -> Option<Self> {
        let held = open_clip(scene, clip)?
            .transform
            .clone()
            .unwrap_or_default();
        (held != transform).then(|| Self {
            op: Op::Transform {
                clip: clip.clone(),
                transform,
            },
            guard: Vec::new(),
        })
    }

    /// Les mouvements de caméra `motion` du clip `clip` (SV-431), entiers ;
    /// `None` dans les mêmes cas que [`Edit::transform`].
    #[must_use]
    pub fn motion(scene: &Scene, clip: &ItemId, motion: Motion) -> Option<Self> {
        let held = open_clip(scene, clip)?.motion.clone().unwrap_or_default();
        (held != motion).then(|| Self {
            op: Op::Motion {
                clip: clip.clone(),
                motion,
            },
            guard: Vec::new(),
        })
    }

    /// Les effets `effects` de l'image du clip `clip` (SV-446), entiers ;
    /// `None` dans les mêmes cas que [`Edit::transform`].
    #[must_use]
    pub fn picture(scene: &Scene, clip: &ItemId, effects: VideoEffects) -> Option<Self> {
        let held = open_clip(scene, clip)?
            .video_effects
            .clone()
            .unwrap_or_default();
        (held != effects).then(|| Self {
            op: Op::Picture {
                clip: clip.clone(),
                effects: Box::new(effects),
            },
            guard: Vec::new(),
        })
    }

    /// La correction de couleur `color` de l'image du clip `clip`
    /// (SV-397), entière ; `None` dans les mêmes cas que
    /// [`Edit::transform`].
    #[must_use]
    pub fn color(scene: &Scene, clip: &ItemId, color: ColorGrade) -> Option<Self> {
        let held = open_clip(scene, clip)?.color.unwrap_or_default();
        (held != color).then(|| Self {
            op: Op::Color {
                clip: clip.clone(),
                color,
            },
            guard: Vec::new(),
        })
    }
}
