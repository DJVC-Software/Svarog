//! Imbriquer et désimbriquer depuis la fenêtre (SV-525) : `nest` et
//! `unnest`, chacun un seul appel, chacun un seul pas d'historique.
//!
//! **Le serveur juge le reste** : une sélection sans clip vidéo, un groupe
//! de liens coupé, un fondu sur une coupe. Ici se lisent le verrou, comme
//! pour tout geste, et ce qu'est un bloc : un clip dont le média est un
//! bloc imbriqué du catalogue.

use super::{Edit, Op};
use crate::domain::scene::{Block, ItemId, Scene};

impl Edit {
    /// Le bloc fait de `clips` ; `None` sans clip, ou si l'un n'est pas un
    /// clip de la scène sur une piste ouverte.
    #[must_use]
    pub fn nest(scene: &Scene, clips: &[ItemId]) -> Option<Self> {
        if clips.is_empty() || !clips.iter().all(|clip| opened(scene, clip).is_some()) {
            return None;
        }
        Some(Self {
            op: Op::Nest(clips.to_vec()),
            guard: Vec::new(),
        })
    }

    /// Le bloc `block` rendu à ses clips ; `None` s'il n'est pas un bloc
    /// imbriqué sur une piste ouverte.
    #[must_use]
    pub fn unnest(scene: &Scene, block: &ItemId) -> Option<Self> {
        let clip = opened(scene, block)?;
        nested(scene, clip).then(|| Self {
            op: Op::Unnest(block.clone()),
            guard: Vec::new(),
        })
    }
}

/// Vrai si `block` est un bloc imbriqué : son média en est un au
/// catalogue de `scene`.
#[must_use]
pub fn nested(scene: &Scene, block: &Block) -> bool {
    let Some(media) = &block.media else {
        return false;
    };
    scene
        .facts()
        .media
        .iter()
        .any(|medium| medium.id == *media && medium.nested.is_some())
}

/// Le clip `clip` de la scène, s'il est sur une piste ouverte.
fn opened<'s>(scene: &'s Scene, clip: &ItemId) -> Option<&'s Block> {
    let open = scene.lanes().iter().filter(|lane| !lane.locked);
    open.flat_map(|lane| lane.clips.items())
        .find(|block| block.id == *clip)
}
