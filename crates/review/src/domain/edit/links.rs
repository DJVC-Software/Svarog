//! Lier et délier des clips depuis la fenêtre (SV-399) : `link` et
//! `unlink`, chacun un seul appel. Liés, des clips se déplacent, se rognent
//! et se coupent ensemble (SV-268) : c'est ainsi que plusieurs clips
//! bougent d'un seul geste, `timeline_edit` n'ayant pas de déplacement
//! par lot.
//!
//! **Le serveur juge le reste** : deux clips sur une même piste, un clip
//! déjà lié. Seul le verrou se lit ici, comme pour tout geste : un groupe
//! sur une piste verrouillée ne partirait que pour être refusé.

use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// Le groupe de liens de `clips` ; `None` pour moins de deux clips, ou
    /// si l'un n'est pas un clip de la scène sur une piste ouverte.
    #[must_use]
    pub fn link(scene: &Scene, clips: &[ItemId]) -> Option<Self> {
        if clips.len() < 2 || !clips.iter().all(|clip| open(scene, clip)) {
            return None;
        }
        Some(Self {
            op: Op::Link {
                clips: clips.to_vec(),
            },
            guard: Vec::new(),
        })
    }

    /// Le clip `clip` sorti de son groupe ; `None` s'il n'est lié à rien,
    /// ou s'il n'est pas sur une piste ouverte.
    #[must_use]
    pub fn unlink(scene: &Scene, clip: &ItemId) -> Option<Self> {
        let open = scene.lanes().iter().filter(|lane| !lane.locked);
        let block = open
            .flat_map(|lane| lane.clips.items())
            .find(|block| block.id == *clip)?;
        block.link.as_ref()?;
        Some(Self {
            op: Op::Unlink { clip: clip.clone() },
            guard: Vec::new(),
        })
    }
}

/// Vrai si `clip` est un clip de la scène sur une piste ouverte.
fn open(scene: &Scene, clip: &ItemId) -> bool {
    let open = scene.lanes().iter().filter(|lane| !lane.locked);
    open.flat_map(|lane| lane.clips.items())
        .any(|block| block.id == *clip)
}
