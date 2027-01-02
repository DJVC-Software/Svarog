//! La forme et la durée d'une transition, choisies d'un geste (SV-444) :
//! une vignette du panneau « Transitions » lâchée sur une coupe, une
//! entrée du clic droit sur une coupe, ou l'inspecteur de la transition
//! choisie. Chaque geste est un seul `set_transition`, ou un
//! `remove_transition`.
//!
//! **Changer la forme garde la durée**, et changer la durée garde la
//! forme : `set_transition` remplace la transition entière, la fenêtre
//! renvoie donc ce qu'on n'a pas touché tel que la scène l'a lu. Une coupe
//! nue prend la durée par défaut d'un fondu (`fades.rs`).

use svarog_timeline::{Timecode, TransitionKind};

use super::fades::standard;
use super::party::Cut;
use super::{Edit, Op};
use crate::domain::scene::{Fade, Lane, Scene, TrackId};

impl Lane {
    /// La transition de la coupe `at`, si elle en porte une.
    #[must_use]
    pub fn fade(&self, at: Timecode) -> Option<&Fade> {
        self.fades.items().iter().find(|fade| fade.at == at)
    }
}

impl Edit {
    /// La transition de forme `kind` sur la coupe `at` de la piste
    /// `track`, à la durée de celle qu'elle remplace, ou à la durée par
    /// défaut ; `None` sans coupe, sur une piste verrouillée, si la coupe
    /// porte déjà cette forme, ou entre deux clips trop courts.
    #[must_use]
    pub fn shape(
        scene: &Scene,
        track: &TrackId,
        at: Timecode,
        kind: TransitionKind,
    ) -> Option<Self> {
        let cut = Cut::take(scene, track, at)?;
        let posed = posed(scene, track, at);
        if posed.is_some_and(|fade| fade.kind == kind) {
            return None;
        }
        let duration = match posed {
            Some(fade) => fade.footprint.duration(),
            None => standard(scene, &cut)?,
        };
        Some(set(cut, duration, kind))
    }

    /// La transition de la coupe `at` de la piste `track` portée à
    /// `duration`, sa forme gardée ; `None` sans transition, sur une piste
    /// verrouillée, ou si elle dure déjà autant.
    #[must_use]
    pub fn stretch(
        scene: &Scene,
        track: &TrackId,
        at: Timecode,
        duration: Timecode,
    ) -> Option<Self> {
        let posed = posed(scene, track, at)?;
        if posed.footprint.duration() == duration {
            return None;
        }
        let cut = Cut::take(scene, track, at)?;
        Some(set(cut, duration, posed.kind.clone()))
    }

    /// La transition de la coupe `at` de la piste `track` retirée ; `None`
    /// sans transition ou sur une piste verrouillée.
    #[must_use]
    pub fn unshape(scene: &Scene, track: &TrackId, at: Timecode) -> Option<Self> {
        posed(scene, track, at)?;
        let cut = Cut::take(scene, track, at)?;
        Some(Self {
            op: Op::Unfade {
                track: cut.track.clone(),
                at,
            },
            guard: vec![cut.outgoing, cut.incoming],
        })
    }
}

/// La transition que la coupe `at` de la piste `track` porte.
fn posed<'s>(scene: &'s Scene, track: &TrackId, at: Timecode) -> Option<&'s Fade> {
    let lane = scene.lanes().iter().find(|lane| lane.track_id == *track)?;
    lane.fade(at)
}

/// Le `set_transition` de `kind` et de `duration` sur `cut`, gardé par ses
/// deux clips.
fn set(cut: Cut, duration: Timecode, kind: TransitionKind) -> Edit {
    Edit {
        op: Op::Fade {
            track: cut.track,
            at: cut.at,
            duration,
            kind,
        },
        guard: vec![cut.outgoing, cut.incoming],
    }
}
