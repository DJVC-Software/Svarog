//! Les clips de l'éditeur : poser, retirer, lier, délier.
//!
//! Poser se défait en retirant le clip, exact et O(log n) : un clip neuf
//! n'a ni transition ni lien à rendre. Retirer emporte les transitions de
//! ses deux coupes et le fait quitter son groupe : se défait en remettant
//! sa piste et les liens tels qu'ils étaient, O(k) pour les k clips,
//! transitions et calques de la piste. Lier et délier n'écrivent que les
//! liens : se défont en les remettant tels qu'ils étaient, O(l) pour l
//! clips liés — un groupe délié revient sous le même identifiant.

use crate::clip::Clip;
use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Restore, restore_track, silent};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::ids::{ClipId, LinkGroupId, TrackId};
use crate::timeline::Timeline;

/// [`Timeline::add_clip`].
struct AddClip {
    track: TrackId,
    clip: Clip,
}

impl Command for AddClip {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        timeline.add_clip(self.track, self.clip.clone())?;
        Ok(((), Some(silent(RemoveClip { id: self.clip.id }))))
    }
}

/// [`Timeline::remove_clip`].
struct RemoveClip {
    id: ClipId,
}

impl Command for RemoveClip {
    type Output = Option<Clip>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Clip>>, Error> {
        let Some(track) = timeline.track_of(self.id) else {
            return Ok((None, None));
        };
        restore_track(
            timeline,
            track,
            |timeline| Ok(timeline.remove_clip(self.id)),
        )
    }
}

/// [`Timeline::link`].
struct Link {
    clips: Vec<ClipId>,
}

impl Command for Link {
    type Output = LinkGroupId;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<LinkGroupId>, Error> {
        let before = timeline.snapshot([]);
        let id = timeline.link(&self.clips)?;
        Ok((id, Some(Box::new(Restore(before)))))
    }
}

/// [`Timeline::unlink`].
struct Unlink {
    clip: ClipId,
}

impl Command for Unlink {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.snapshot([]);
        timeline.unlink(self.clip)?;
        Ok(((), Some(Box::new(Restore(before)))))
    }
}

impl Editor {
    /// [`Timeline::add_clip`] ; se défait en retirant le clip.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::add_clip`].
    pub fn add_clip(&mut self, track: TrackId, clip: Clip) -> Result<(), Error> {
        let command = AddClip { track, clip };
        self.history
            .execute(&mut self.timeline, &command, EditKind::AddClip)
    }

    /// [`Timeline::remove_clip`] ; se défait en remettant sa piste et les
    /// liens tels qu'ils étaient. Rien à défaire si aucun clip ne porte
    /// `id`.
    pub fn remove_clip(&mut self, id: ClipId) -> Option<Clip> {
        // `RemoveClip` ne refuse rien : un clip absent rend `None` sans
        // rien écrire.
        self.history
            .execute(&mut self.timeline, &RemoveClip { id }, EditKind::RemoveClip)
            .unwrap_or(None)
    }

    /// [`Timeline::link`] ; se défait en remettant les liens tels qu'ils
    /// étaient.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::link`].
    pub fn link(&mut self, clips: &[ClipId]) -> Result<LinkGroupId, Error> {
        let command = Link {
            clips: clips.to_vec(),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::Link)
    }

    /// [`Timeline::unlink`] ; se défait en remettant les liens tels qu'ils
    /// étaient, le groupe dissous compris, sous le même identifiant.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::unlink`].
    pub fn unlink(&mut self, clip: ClipId) -> Result<(), Error> {
        self.history
            .execute(&mut self.timeline, &Unlink { clip }, EditKind::Unlink)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{editor, fade, placed, seconds_at, shape};
    use crate::error::{HistoryError, LinkError};
    use crate::timecode::Timecode;
    use crate::timeline::LinkGroup;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn add_clip_undoes_by_removing_it_and_redoes_it_in_place() -> TestResult {
        let mut editor = editor()?;
        let (track, _) = placed(&mut editor, 0, 2)?;
        let before = shape(editor.timeline());
        let later = seconds_at(&mut editor, 5, 1)?;
        editor.add_clip(track, later)?;
        let after = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        Ok(())
    }

    #[test]
    fn remove_clip_undoes_with_its_transitions_and_its_link() -> TestResult {
        let mut editor = editor()?;
        let (video, first) = placed(&mut editor, 0, 2)?;
        let second = seconds_at(&mut editor, 2, 2)?;
        editor.add_clip(video, second)?;
        let (_, sound) = placed(&mut editor, 0, 2)?;
        editor.set_transition(video, Timecode::new(2, 1)?, fade(1, 2)?)?;
        let group = editor.link(&[first.id, sound.id])?;
        let before = shape(editor.timeline());
        assert_eq!(editor.remove_clip(first.id), Some(first));
        assert_eq!(editor.timeline().link_of(sound.id), None);
        let after = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        assert_eq!(
            editor.timeline().link_of(sound.id).map(LinkGroup::id),
            Some(group),
            "le groupe revient sous son identifiant"
        );
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        let unknown: ClipId = editor.fresh()?;
        assert_eq!(editor.remove_clip(unknown), None);
        editor.undo()?;
        assert_eq!(
            shape(editor.timeline()),
            before,
            "rien à défaire pour un absent"
        );
        Ok(())
    }

    #[test]
    fn link_and_unlink_undo_to_the_previous_links_under_the_same_group_id() -> TestResult {
        let mut editor = editor()?;
        let (_, image) = placed(&mut editor, 0, 2)?;
        let (_, sound) = placed(&mut editor, 0, 2)?;
        let unlinked = shape(editor.timeline());
        let group = editor.link(&[image.id, sound.id])?;
        let linked = shape(editor.timeline());
        editor.unlink(image.id)?;
        assert_eq!(shape(editor.timeline()), unlinked);
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), linked);
        assert_eq!(
            editor.timeline().link_of(image.id).map(LinkGroup::id),
            Some(group)
        );
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), unlinked);
        editor.redo()?;
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), unlinked);
        assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
        assert_eq!(
            editor.unlink(image.id),
            Err(LinkError::NotLinked { clip: image.id }.into())
        );
        Ok(())
    }
}
