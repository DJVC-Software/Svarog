//! Poser ou retirer le fondu enchaîné d'une coupe d'un seul geste
//! (SV-400) : le menu du clic droit d'un clip, ou Ctrl+T à la tête de
//! lecture. Le fondu posé ainsi a la durée par défaut ; Alt+glisser un
//! bord en règle une autre (`domain/grip/reach.rs`).
//!
//! **Une demi-seconde, ramenée au plus court des deux clips** : le serveur
//! refuse un fondu plus long (`transition_too_long`). Comme celui du
//! glissé, il dure un nombre pair de trames, deux au moins : son emprise,
//! à cheval sur la coupe, tombe sur la grille des trames.

use svarog_timeline::{Ratio, Timecode, TransitionKind};

use super::party::Cut;
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Lane, Scene};

impl Lane {
    /// La coupe `at` de la piste : `None` si aucun clip n'y finit ou aucun
    /// n'y commence, sinon vrai si elle porte un fondu.
    #[must_use]
    pub fn fade_at(&self, at: Timecode) -> Option<bool> {
        let clips = self.clips.items();
        let ends = clips.iter().any(|block| block.span.end() == at);
        let starts = clips.iter().any(|block| block.span.start() == at);
        let faded = self.fades.items().iter().any(|fade| fade.at == at);
        (ends && starts).then_some(faded)
    }
}

impl Edit {
    /// Le fondu de la coupe `at`, sur la piste du clip `clip`, retiré s'il
    /// y est, posé à la durée par défaut sinon ; `None` sans coupe en `at`,
    /// sur une piste verrouillée, ou entre deux clips trop courts pour un
    /// fondu de deux trames.
    ///
    /// Sa garde est les deux clips de la coupe.
    #[must_use]
    pub fn cross_fade(scene: &Scene, clip: &ItemId, at: Timecode) -> Option<Self> {
        let lane = scene
            .lanes()
            .iter()
            .find(|lane| lane.clips.items().iter().any(|block| block.id == *clip))?;
        let cut = Cut::take(scene, &lane.track_id, at)?;
        let op = if lane.fade_at(at)? {
            Op::Unfade {
                track: cut.track.clone(),
                at,
            }
        } else {
            Op::Fade {
                track: cut.track.clone(),
                at,
                duration: standard(scene, &cut)?,
                kind: TransitionKind::CrossFade,
            }
        };
        Some(Self {
            op,
            guard: vec![cut.outgoing, cut.incoming],
        })
    }
}

/// La durée par défaut d'un fondu sur `cut` : une demi-seconde, ramenée au
/// plus court des deux clips, en un nombre pair de trames ; `None` sous
/// deux trames.
pub(super) fn standard(scene: &Scene, cut: &Cut) -> Option<Timecode> {
    let rate = scene.frame_rate();
    let shorter = cut
        .outgoing
        .span
        .duration()
        .min(cut.incoming.span.duration());
    let wanted = Timecode::new(1, 4).ok()?;
    let half = wanted.min(shorter.checked_mul_ratio(Ratio::HALF).ok()?);
    let frames = half.frame_containing(rate).ok()?;
    (frames >= 1)
        .then(|| Timecode::from_frames(frames.checked_mul(2)?, rate).ok())
        .flatten()
}
