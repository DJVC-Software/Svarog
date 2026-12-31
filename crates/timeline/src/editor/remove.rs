//! Les retraits de l'éditeur : un clip en refermant le trou, un
//! intervalle d'une piste en le laissant, un intervalle de toutes les
//! pistes en le refermant.
//!
//! Aucun des trois n'a d'inverse exact simple : refermer un trou emporte
//! les calques qu'il contenait et les transitions de ses coupes, un
//! retrait d'intervalle rogne et scinde ce qu'il touche, et un clip
//! retiré quitte son groupe. L'inverse est l'instantané des pistes
//! touchées (`timeline/snapshot.rs`) : la piste visée pour `ripple_delete`
//! et `lift`, O(k) pour ses k clips, transitions et calques ; la pile
//! entière pour `extract`, O(n). Un `lift` ou un `extract` d'un intervalle
//! vide se garde tout de même : la timeline ne dit pas qu'ils n'ont rien
//! écrit, et le défaire ne change rien.

use crate::clip::Clip;
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, restore_all, restore_track};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timeline::Timeline;

/// [`Timeline::ripple_delete`].
struct RippleDelete {
    track: TrackId,
    clip: ClipId,
}

impl Command for RippleDelete {
    type Output = Clip;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Clip>, Error> {
        restore_track(timeline, self.track, |timeline| {
            timeline.ripple_delete(self.track, self.clip)
        })
    }
}

/// [`Timeline::lift`].
struct Lift {
    track: TrackId,
    range: TimeRange,
}

impl Command for Lift {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        restore_track(timeline, self.track, |timeline| {
            timeline.lift(self.track, self.range)
        })
    }
}

/// [`Timeline::extract`].
struct Extract {
    range: TimeRange,
}

impl Command for Extract {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        restore_all(timeline, |timeline| timeline.extract(self.range))
    }
}

impl Editor {
    /// [`Timeline::ripple_delete`] ; se défait en remettant la piste telle
    /// qu'elle était, les liens du clip avec.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::ripple_delete`].
    pub fn ripple_delete(&mut self, track: TrackId, clip: ClipId) -> Result<Clip, Error> {
        let command = RippleDelete { track, clip };
        self.history
            .execute(&mut self.timeline, &command, EditKind::RippleDelete)
    }

    /// [`Timeline::lift`] ; se défait en remettant la piste telle qu'elle
    /// était.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::lift`].
    pub fn lift(&mut self, track: TrackId, range: TimeRange) -> Result<(), Error> {
        self.history
            .execute(&mut self.timeline, &Lift { track, range }, EditKind::Lift)
    }

    /// [`Timeline::extract`] ; se défait en remettant la pile entière telle
    /// qu'elle était.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::extract`].
    pub fn extract(&mut self, range: TimeRange) -> Result<(), Error> {
        self.history
            .execute(&mut self.timeline, &Extract { range }, EditKind::Extract)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{editor, fade, layer, placed, seconds, seconds_at, shape, span};
    use crate::timecode::Timecode;
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    /// `[0, 2)`, `[2, 4)`, `[4, 6)` sur une piste vidéo, un fondu d'une
    /// demi-seconde sur chaque coupe, et un clip `[0, 6)` lié au premier
    /// sur une piste audio.
    fn faded_pair(editor: &mut Editor) -> Result<(TrackId, [Clip; 3]), Error> {
        let (track, first) = placed(editor, 0, 2)?;
        let second = seconds_at(editor, 2, 2)?;
        let third = seconds_at(editor, 4, 2)?;
        editor.add_clip(track, second.clone())?;
        editor.add_clip(track, third.clone())?;
        for at in [2, 4] {
            editor.set_transition(track, Timecode::new(at, 1)?, fade(1, 2)?)?;
        }
        let (_, sound) = placed(editor, 0, 6)?;
        editor.link(&[first.id, sound.id])?;
        Ok((track, [first, second, third]))
    }

    #[test]
    fn ripple_delete_undoes_with_the_transitions_and_the_link_of_the_clip() -> TestResult {
        let mut editor = editor()?;
        let (track, [first, _, _]) = faded_pair(&mut editor)?;
        let before = shape(editor.timeline());
        assert_eq!(editor.ripple_delete(track, first.id)?, first);
        let after = shape(editor.timeline());
        assert_ne!(after, before);
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        Ok(())
    }

    #[test]
    fn lift_undoes_the_trimmed_rests_and_the_dropped_transitions() -> TestResult {
        let mut editor = editor()?;
        let (track, _) = faded_pair(&mut editor)?;
        let before = shape(editor.timeline());
        editor.lift(track, span(1, 5)?)?;
        let after = shape(editor.timeline());
        assert_ne!(after, before);
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        editor.undo()?;
        editor.lift(track, span(7, 9)?)?;
        assert_eq!(shape(editor.timeline()), before, "un intervalle vide");
        editor.undo()?;
        assert_eq!(
            shape(editor.timeline()),
            before,
            "se défait sans rien changer"
        );
        Ok(())
    }

    #[test]
    fn extract_undoes_every_track_including_the_layers_it_took() -> TestResult {
        let mut editor = editor()?;
        let (video, _) = faded_pair(&mut editor)?;
        let text = editor.add_track(TrackKind::Text, "T")?;
        for at in [0, 2, 5] {
            let layer = layer(&mut editor, seconds(at)?, seconds(1)?)?;
            editor.add_layer(text, layer)?;
        }
        editor.set_locked(video, true)?;
        let before = shape(editor.timeline());
        editor.extract(span(1, 5)?)?;
        let after = shape(editor.timeline());
        assert_ne!(after, before);
        assert_eq!(
            editor
                .timeline()
                .track(text)
                .map(|track| track.layers().count()),
            Some(2),
            "le calque entièrement dedans est parti"
        );
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        Ok(())
    }
}
