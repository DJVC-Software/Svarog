//! Les transitions de l'éditeur : poser sur une coupe, retirer.
//!
//! L'inverse est exact et O(p + log n) : poser se défait en remettant la
//! transition remplacée, ou en retirant la neuve s'il n'y en avait pas ;
//! retirer se défait en reposant la transition retirée. Poser la même
//! transition sur la même coupe, ou retirer d'une coupe nue, n'écrit
//! rien et ne se garde pas.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, silent};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::TrackId;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::transition::Transition;

/// [`Track::set_transition`](crate::Track::set_transition) sur la piste
/// `track`.
struct SetTransition {
    track: TrackId,
    at: Timecode,
    transition: Transition,
}

impl Command for SetTransition {
    type Output = Option<Transition>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Transition>>, Error> {
        let track = timeline
            .track_mut(self.track)
            .ok_or(Error::UnknownTrack { track: self.track })?;
        let previous = track.set_transition(self.at, self.transition.clone())?;
        let inverse = match &previous {
            Some(replaced) if *replaced == self.transition => None,
            Some(replaced) => Some(silent(Self {
                track: self.track,
                at: self.at,
                transition: replaced.clone(),
            })),
            None => Some(silent(RemoveTransition {
                track: self.track,
                at: self.at,
            })),
        };
        Ok((previous, inverse))
    }
}

/// [`Track::remove_transition`](crate::Track::remove_transition) sur la
/// piste `track`.
struct RemoveTransition {
    track: TrackId,
    at: Timecode,
}

impl Command for RemoveTransition {
    type Output = Option<Transition>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Transition>>, Error> {
        let removed = timeline
            .track_mut(self.track)
            .and_then(|track| track.remove_transition(self.at));
        let inverse = removed.clone().map(|transition| {
            silent(SetTransition {
                track: self.track,
                at: self.at,
                transition,
            })
        });
        Ok((removed, inverse))
    }
}

impl Editor {
    /// [`Track::set_transition`](crate::Track::set_transition) sur la
    /// piste `track` : pose `transition` sur la coupe `at` et rend celle
    /// qu'elle remplace. Se défait en remettant la remplacée, ou en
    /// retirant la posée.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// puis celles de [`Track::set_transition`](crate::Track::set_transition).
    pub fn set_transition(
        &mut self,
        track: TrackId,
        at: Timecode,
        transition: Transition,
    ) -> Result<Option<Transition>, Error> {
        let command = SetTransition {
            track,
            at,
            transition,
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetTransition)
    }

    /// [`Track::remove_transition`](crate::Track::remove_transition) sur la
    /// piste `track` : retire la transition de la coupe `at` et la rend ;
    /// `None`, et rien à défaire, si la piste ou la transition manque. Se
    /// défait en la reposant.
    pub fn remove_transition(&mut self, track: TrackId, at: Timecode) -> Option<Transition> {
        // `RemoveTransition` ne refuse rien : une piste ou une coupe sans
        // transition rend `None` sans rien écrire.
        self.history
            .execute(
                &mut self.timeline,
                &RemoveTransition { track, at },
                EditKind::RemoveTransition,
            )
            .unwrap_or(None)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{editor, fade, placed, seconds_at, shape};
    use crate::error::HistoryError;

    use super::*;

    type TestResult = Result<(), Error>;

    /// Une piste et deux clips bout à bout, la coupe en 2 s.
    fn cut(editor: &mut Editor) -> Result<(TrackId, Timecode), Error> {
        let (track, _) = placed(editor, 0, 2)?;
        let second = seconds_at(editor, 2, 2)?;
        editor.add_clip(track, second)?;
        Ok((track, Timecode::new(2, 1)?))
    }

    #[test]
    fn set_transition_undoes_by_removing_it_or_putting_the_replaced_one_back() -> TestResult {
        let mut editor = editor()?;
        let (track, at) = cut(&mut editor)?;
        let bare = shape(editor.timeline());
        assert_eq!(editor.set_transition(track, at, fade(1, 2)?)?, None);
        let half = shape(editor.timeline());
        assert_eq!(
            editor.set_transition(track, at, fade(1, 4)?)?,
            Some(fade(1, 2)?)
        );
        let quarter = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), half, "la remplacée est de retour");
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), bare, "la coupe est nue");
        editor.redo()?;
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), quarter);
        Ok(())
    }

    #[test]
    fn remove_transition_undoes_by_putting_it_back() -> TestResult {
        let mut editor = editor()?;
        let (track, at) = cut(&mut editor)?;
        editor.set_transition(track, at, fade(1, 2)?)?;
        let faded = shape(editor.timeline());
        assert_eq!(editor.remove_transition(track, at), Some(fade(1, 2)?));
        let bare = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), faded);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), bare);
        Ok(())
    }

    #[test]
    fn the_same_transition_twice_and_a_bare_cut_leave_nothing_to_undo() -> TestResult {
        let mut editor = editor()?;
        let (track, at) = cut(&mut editor)?;
        let two_clips = shape(editor.timeline());
        assert_eq!(editor.remove_transition(track, at), None);
        editor.undo()?;
        assert_ne!(
            shape(editor.timeline()),
            two_clips,
            "le retour défait la pose du second clip, pas le retrait sans effet"
        );
        editor.redo()?;
        assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
        editor.set_transition(track, at, fade(1, 2)?)?;
        assert_eq!(
            editor.set_transition(track, at, fade(1, 2)?)?,
            Some(fade(1, 2)?)
        );
        editor.undo()?;
        assert_eq!(
            editor
                .timeline()
                .track(track)
                .and_then(|track| track.transition_at(at)),
            None,
            "un seul retour retire la seule pose"
        );
        let unknown: TrackId = editor.fresh()?;
        assert_eq!(
            editor.set_transition(unknown, at, fade(1, 2)?),
            Err(Error::UnknownTrack { track: unknown })
        );
        assert_eq!(editor.remove_transition(unknown, at), None);
        Ok(())
    }
}
