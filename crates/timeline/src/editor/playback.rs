//! La lecture d'un clip dans l'éditeur : l'activer, le désactiver, changer
//! sa vitesse (SV-270), régler son son (SV-391).
//!
//! L'inverse est exact et O(log n) : remettre l'état d'avant, ou la
//! vitesse d'avant — la fin revient où elle était, et la transition que
//! la coupe quittée avait emportée revient avec elle, sur cette coupe.
//! Le même état, ou la même vitesse, n'écrit rien et ne se garde pas. Les
//! règles et les refus sont ceux de la timeline (`timeline/playback.rs`) :
//! la vitesse nulle refusée à l'écriture, le verrou, la trame, le voisin,
//! la transition du début qui doit encore tenir, et aucun membre lié qui
//! suive.

use crate::clip::ClipSound;
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Inverse};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::ClipId;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::playback::Retimed;
use crate::transition::Transition;

#[cfg(test)]
mod tests;

/// [`Timeline::set_enabled`].
struct SetEnabled {
    clip: ClipId,
    enabled: bool,
}

impl Command for SetEnabled {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.set_enabled(self.clip, self.enabled)?;
        let inverse = (before != self.enabled).then(|| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                enabled: before,
            });
            inverse
        });
        Ok(((), inverse))
    }
}

/// [`Timeline::set_speed`], puis `restored` reposée sur sa coupe : ce
/// que l'inverse d'une vitesse qui l'avait emportée remet. Seul un
/// inverse en porte une.
struct SetSpeed {
    clip: ClipId,
    speed: Ratio,
    restored: Option<(Timecode, Transition)>,
}

impl Command for SetSpeed {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let Retimed { speed, dropped } = timeline.set_speed(self.clip, self.speed)?;
        if let Some((cut, transition)) = self.restored.clone() {
            // Un inverse s'applique à l'état que l'aller a laissé : la fin
            // revient sur la coupe qu'elle avait quittée, où la transition
            // tenait. La poser ne refuse donc pas après la vitesse écrite.
            let track = timeline
                .track_of(self.clip)
                .ok_or(Error::UnknownClip { clip: self.clip })?;
            timeline
                .track_mut(track)
                .ok_or(Error::UnknownTrack { track })?
                .set_transition(cut, transition)?;
        }
        let inverse = (speed != self.speed).then(|| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                speed,
                restored: dropped,
            });
            inverse
        });
        Ok(((), inverse))
    }
}

/// [`Timeline::set_sound`].
struct SetSound {
    clip: ClipId,
    sound: ClipSound,
}

impl Command for SetSound {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.set_sound(self.clip, self.sound)?;
        let inverse = (before != self.sound).then(|| {
            let inverse: Inverse = Box::new(Self {
                clip: self.clip,
                sound: before,
            });
            inverse
        });
        Ok(((), inverse))
    }
}

impl Editor {
    /// Active le clip `clip`, ou le désactive : désactivé, il garde sa
    /// place sans sortir au rendu. Se défait en remettant l'état d'avant.
    /// Seul le clip nommé change, non les membres de son groupe de liens.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée.
    pub fn set_enabled(&mut self, clip: ClipId, enabled: bool) -> Result<(), Error> {
        let command = SetEnabled { clip, enabled };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetEnabled)
    }

    /// Donne au clip `clip` la vitesse `speed` : sa position et sa source
    /// restent, sa fin suit, la transition de la coupe qu'elle quitte part
    /// avec elle. Se défait en remettant la vitesse d'avant et cette
    /// transition. Seul le clip nommé change, non les membres de son
    /// groupe de liens.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée ;
    /// [`Error::ZeroSpeed`] si la vitesse est nulle ; [`Error::Overflow`]
    /// si la durée à cette vitesse ou la fin sort de l'étendue de
    /// [`Timecode`] ; [`GridError::OffFrame`](crate::GridError::OffFrame)
    /// si l'écart de la fin tombe entre deux trames ; [`Error::Collision`]
    /// si la fin allongée rencontre un voisin ;
    /// [`Error::TransitionTooLong`] si la transition du début ne tient plus
    /// dans le clip. Rien n'est écrit sur refus.
    pub fn set_speed(&mut self, clip: ClipId, speed: Ratio) -> Result<(), Error> {
        let command = SetSpeed {
            clip,
            speed,
            restored: None,
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetSpeed)
    }

    /// Règle le son du clip `clip` : son volume ou l'un de ses fondus
    /// (SV-391). Se défait en lui rendant le réglage d'avant ; le même
    /// réglage n'écrit rien et ne se garde pas. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée ;
    /// [`Error::FadesTooLong`] si un fondu est négatif ou si les deux ne
    /// tiennent pas dans le clip. Rien n'est écrit sur refus.
    pub fn set_sound(&mut self, clip: ClipId, sound: ClipSound) -> Result<(), Error> {
        let command = SetSound { clip, sound };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetSound)
    }
}
