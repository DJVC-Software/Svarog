//! Les pistes de l'éditeur : ajouter, retirer, nommer, rendre muette,
//! verrouiller.
//!
//! Ajouter se défait en retirant la piste, O(p) pour p pistes ; retirer
//! se défait en remettant la pile entière, la piste à son rang avec ses
//! clips et les liens qu'ils avaient quittés, O(n). Un réglage se défait
//! en remettant le précédent, O(p) ; le même réglage deux fois n'écrit
//! rien et ne se garde pas. Ce que [`Timeline::track_mut`] laisse écrire
//! hors des clips, c'est cela : les transitions et les calques ont leurs
//! propres modules.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Inverse, restore_all, silent};
use crate::editor::kind::EditKind;
use crate::editor::setting::Setting;
use crate::error::Error;
use crate::ids::TrackId;
use crate::timeline::Timeline;
use crate::track::{Track, TrackKind};
use crate::volume::Volume;

/// [`Timeline::add_track`].
struct AddTrack {
    kind: TrackKind,
    name: String,
}

impl Command for AddTrack {
    type Output = TrackId;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<TrackId>, Error> {
        let id = timeline.add_track(self.kind, self.name.clone())?;
        Ok((id, Some(silent(RemoveTrack { id }))))
    }
}

/// [`Timeline::remove_track`].
struct RemoveTrack {
    id: TrackId,
}

impl Command for RemoveTrack {
    type Output = Option<Track>;

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<Option<Track>>, Error> {
        if timeline.track(self.id).is_none() {
            return Ok((None, None));
        }
        restore_all(timeline, |timeline| Ok(timeline.remove_track(self.id)))
    }
}

/// Écrire un réglage d'une piste, en gardant le précédent pour y revenir.
struct SetTrack {
    track: TrackId,
    setting: Setting,
}

impl Command for SetTrack {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let track = timeline
            .track_mut(self.track)
            .ok_or(Error::UnknownTrack { track: self.track })?;
        let inverse = self.setting.write(track).map(|setting| {
            let inverse: Inverse = Box::new(Self {
                track: self.track,
                setting,
            });
            inverse
        });
        Ok(((), inverse))
    }
}

impl Editor {
    /// [`Timeline::add_track`] ; se défait en retirant la piste.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::add_track`].
    pub fn add_track(
        &mut self,
        kind: TrackKind,
        name: impl Into<String>,
    ) -> Result<TrackId, Error> {
        let command = AddTrack {
            kind,
            name: name.into(),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::AddTrack)
    }

    /// [`Timeline::remove_track`] ; se défait en remettant la pile entière,
    /// la piste à son rang et les liens de ses clips avec. Rien à défaire
    /// si aucune piste ne porte `id`.
    pub fn remove_track(&mut self, id: TrackId) -> Option<Track> {
        // `RemoveTrack` ne refuse rien : une piste absente rend `None` sans
        // rien écrire.
        self.history
            .execute(
                &mut self.timeline,
                &RemoveTrack { id },
                EditKind::RemoveTrack,
            )
            .unwrap_or(None)
    }

    /// Nomme la piste `track` ; se défait en lui rendant son nom d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn rename_track(&mut self, track: TrackId, name: impl Into<String>) -> Result<(), Error> {
        self.set_track(track, Setting::Name(name.into()))
    }

    /// Rend la piste `track` muette, ou non ; se défait en remettant
    /// l'état d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_muted(&mut self, track: TrackId, muted: bool) -> Result<(), Error> {
        self.set_track(track, Setting::Muted(muted))
    }

    /// Verrouille la piste `track`, ou la déverrouille ; se défait en
    /// remettant l'état d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_locked(&mut self, track: TrackId, locked: bool) -> Result<(), Error> {
        self.set_track(track, Setting::Locked(locked))
    }

    /// Règle le volume de la piste `track` ; se défait en lui rendant le
    /// précédent.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_volume(&mut self, track: TrackId, volume: Volume) -> Result<(), Error> {
        self.set_track(track, Setting::Volume(volume))
    }

    pub(super) fn set_track(&mut self, track: TrackId, setting: Setting) -> Result<(), Error> {
        let kind = setting.kind();
        let command = SetTrack { track, setting };
        self.history.execute(&mut self.timeline, &command, kind)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::{editor, placed, shape};
    use crate::error::HistoryError;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn add_track_undoes_by_removing_it_and_redoes_under_the_same_id() -> TestResult {
        let mut editor = editor()?;
        let before = shape(editor.timeline());
        let video = editor.add_track(TrackKind::Video, "V1")?;
        let after = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        assert_eq!(editor.timeline().track(video), None);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        assert_eq!(editor.timeline().track(video).map(Track::id), Some(video));
        let next = editor.add_track(TrackKind::Audio, "A1")?;
        assert_ne!(next, video, "l'identifiant rendu n'est pas resservi");
        Ok(())
    }

    #[test]
    fn remove_track_undoes_by_putting_it_back_at_its_rank_with_its_links() -> TestResult {
        let mut editor = editor()?;
        let (video, image) = placed(&mut editor, 0, 2)?;
        let (audio, sound) = placed(&mut editor, 0, 2)?;
        placed(&mut editor, 1, 1)?;
        editor.link(&[image.id, sound.id])?;
        let before = shape(editor.timeline());
        let removed = editor.remove_track(audio);
        assert_eq!(removed.as_ref().map(Track::id), Some(audio));
        assert_eq!(
            editor.timeline().link_of(image.id),
            None,
            "le groupe s'est dissous"
        );
        let after = shape(editor.timeline());
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        assert_eq!(editor.timeline().tracks()[1].id(), audio, "à son rang");
        assert_eq!(editor.timeline().tracks()[0].id(), video);
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before);
        Ok(())
    }

    #[test]
    fn removing_an_unknown_track_leaves_nothing_to_undo() -> TestResult {
        let mut editor = editor()?;
        let unknown: TrackId = editor.fresh()?;
        assert_eq!(editor.remove_track(unknown), None);
        assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
        Ok(())
    }

    #[test]
    fn track_settings_undo_to_the_previous_value_and_the_same_value_is_not_kept() -> TestResult {
        let mut editor = editor()?;
        let video = editor.add_track(TrackKind::Video, "V1")?;
        let named = shape(editor.timeline());
        editor.rename_track(video, "Caméra")?;
        editor.set_muted(video, true)?;
        editor.set_locked(video, true)?;
        editor.set_locked(video, true)?;
        let read = |editor: &Editor| {
            editor
                .timeline()
                .track(video)
                .map(|track| (track.name.clone(), track.muted, track.locked))
        };
        assert_eq!(read(&editor), Some(("Caméra".to_owned(), true, true)));
        editor.undo()?;
        assert_eq!(read(&editor), Some(("Caméra".to_owned(), true, false)));
        editor.undo()?;
        editor.undo()?;
        assert_eq!(
            shape(editor.timeline()),
            named,
            "trois réglages, trois retours"
        );
        editor.redo()?;
        assert_eq!(read(&editor), Some(("Caméra".to_owned(), false, false)));
        let unknown: TrackId = editor.fresh()?;
        assert_eq!(
            editor.set_muted(unknown, true),
            Err(Error::UnknownTrack { track: unknown })
        );
        Ok(())
    }
}
