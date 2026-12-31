//! Ce que la carte « Effets d'extension » fait d'un clip (SV-510) : la
//! liste entière de ses effets d'extension, écrite par un seul `set_clip`
//! à chaque geste — ajouter, régler, éteindre, retirer, réordonner —,
//! sous les règles de `clip.rs`.

use svarog_timeline::ExtensionEffect;

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// Les effets d'extension `effects` du clip `clip`, la liste entière ;
    /// `None` si la scène ne porte pas ce clip, si sa piste est
    /// verrouillée, ou si le clip les a déjà.
    #[must_use]
    pub fn extension_effects(
        scene: &Scene,
        clip: &ItemId,
        effects: Vec<ExtensionEffect>,
    ) -> Option<Self> {
        let held = &open_clip(scene, clip)?.extension_effects;
        (*held != effects).then(|| Self {
            op: Op::Added(clip.clone(), effects),
            guard: Vec::new(),
        })
    }
}
