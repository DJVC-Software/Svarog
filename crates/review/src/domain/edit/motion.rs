//! L'entrée et la sortie animées d'un titre (SV-427) : ce que la carte
//! « Animation » de l'inspecteur demande, les deux côtés ensemble.

use svarog_timeline::TextMotion;

use super::Edit;
use super::title::{LayerChange, layer, update};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// Pose `motion` sur le titre `id`, entrée et sortie ensemble ; `None`
    /// si le titre manque, s'il n'est pas habillé, ou si rien ne change.
    #[must_use]
    pub fn animate(scene: &Scene, id: &ItemId, motion: TextMotion) -> Option<Self> {
        let (_, block) = layer(scene, id)?;
        let now = block.title.as_ref()?.motion;
        (motion != now).then(|| update(id, LayerChange::Motion(motion), Vec::new()))
    }
}
