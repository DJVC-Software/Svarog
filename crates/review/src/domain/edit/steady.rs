//! Ce que la carte « Stabilisation » fait d'un clip (SV-522) : son
//! réglage entier, écrit par un seul `set_clip` à chaque geste, ou l'arrêt
//! de l'analyse de son média, sous les règles de `clip.rs`.

use svarog_timeline::Stabilization;

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// La stabilisation `steady` du clip `clip` ; `None` si la scène ne
    /// porte pas ce clip, si sa piste est verrouillée, ou s'il l'a déjà.
    #[must_use]
    pub fn stabilization(scene: &Scene, clip: &ItemId, steady: Stabilization) -> Option<Self> {
        let held = open_clip(scene, clip)?.stabilization;
        (held != steady).then(|| Self {
            op: Op::Steady(clip.clone(), Some(steady)),
            guard: Vec::new(),
        })
    }

    /// L'arrêt de l'analyse du média du clip `clip` ; `None` si la scène
    /// ne porte pas ce clip, ou si sa piste est verrouillée.
    #[must_use]
    pub fn steady_cancel(scene: &Scene, clip: &ItemId) -> Option<Self> {
        open_clip(scene, clip)?;
        Some(Self {
            op: Op::Steady(clip.clone(), None),
            guard: Vec::new(),
        })
    }
}
