//! Ce que l'inspecteur et le moniteur font de la transparence d'un clip
//! (SV-447) : son incrustation, prise à la pipette ou réglée, et son
//! masque, posé, glissé ou animé ; chacun écrit entier par un seul
//! `set_clip`, sous les règles de `clip.rs`.

use svarog_timeline::{Key, Mask, VideoEffects};

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// L'incrustation `key` du clip `clip`, ou son retrait ; `None` si la
    /// scène ne porte pas ce clip, si sa piste est verrouillée, ou si le
    /// clip l'a déjà.
    #[must_use]
    pub fn key(scene: &Scene, clip: &ItemId, key: Option<Key>) -> Option<Self> {
        let held = effects(scene, clip)?.key;
        (held != key).then(|| Self {
            op: Op::Key {
                clip: clip.clone(),
                key,
            },
            guard: Vec::new(),
        })
    }

    /// Le masque `mask` du clip `clip`, entier, ou son retrait ; `None`
    /// dans les mêmes cas que [`Edit::key`].
    #[must_use]
    pub fn mask(scene: &Scene, clip: &ItemId, mask: Option<Mask>) -> Option<Self> {
        let held = effects(scene, clip)?.mask;
        (held != mask).then(|| Self {
            op: Op::Mask {
                clip: clip.clone(),
                mask: mask.map(Box::new),
            },
            guard: Vec::new(),
        })
    }
}

/// Les effets de l'image du clip `clip`, s'il est réglable.
fn effects(scene: &Scene, clip: &ItemId) -> Option<VideoEffects> {
    let block = open_clip(scene, clip)?;
    Some(block.video_effects.clone().unwrap_or_default())
}
