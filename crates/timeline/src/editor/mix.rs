//! Les réglages de mélange d'une piste : le solo et le panoramique
//! (SV-413), le ducking (SV-414). Ils passent par la commande des autres réglages de piste
//! (`tracks.rs`) : un réglage se défait en remettant le précédent, et le
//! même deux fois n'écrit rien.

use crate::duck::Duck;
use crate::editor::Editor;
use crate::editor::setting::Setting;
use crate::error::Error;
use crate::ids::TrackId;
use crate::pan::Pan;
use crate::track::TrackKind;

impl Editor {
    /// Met la piste `track` en solo, ou l'en sort ; se défait en remettant
    /// l'état d'avant. Ce qu'on entend se lit par
    /// [`Timeline::heard`](crate::Timeline::heard).
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_solo(&mut self, track: TrackId, solo: bool) -> Result<(), Error> {
        self.set_track(track, Setting::Solo(solo))
    }

    /// Règle le panoramique de la piste `track` ; se défait en lui rendant
    /// le précédent.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_track_pan(&mut self, track: TrackId, pan: Pan) -> Result<(), Error> {
        self.set_track(track, Setting::Pan(pan))
    }

    /// Fait baisser la piste `track` sous une autre, ou l'en libère
    /// (`None`) ; se défait en lui rendant le ducking précédent.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si `track` ou la piste qui parle n'existe
    /// pas ; [`Error::SelfDuck`] si elle baisserait sous elle-même.
    pub fn set_duck(&mut self, track: TrackId, duck: Option<Duck>) -> Result<(), Error> {
        if let Some(Duck { under, .. }) = duck {
            if under == track {
                return Err(Error::SelfDuck { track });
            }
            if self.timeline().track(under).is_none() {
                return Err(Error::UnknownTrack { track: under });
            }
        }
        self.set_track(track, Setting::Duck(duck))
    }

    /// Marque la piste `track` comme portant du contenu généré (SV-474),
    /// ou l'en démarque ; se défait en remettant l'état d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant.
    pub fn set_synthetic(&mut self, track: TrackId, synthetic: bool) -> Result<(), Error> {
        self.set_track(track, Setting::Synthetic(synthetic))
    }

    /// Fait de la piste audio `track` une piste guide (SV-485), ou l'en
    /// retire ; se défait en remettant l'état d'avant. Ce qui part au
    /// rendu se lit par [`Timeline::exported`](crate::Timeline::exported).
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::WrongTrackKind`] si elle n'est pas audio : le guide est un
    /// son qu'on écoute, pas une image qu'on cache.
    pub fn set_guide(&mut self, track: TrackId, guide: bool) -> Result<(), Error> {
        let kind = self
            .timeline()
            .track(track)
            .ok_or(Error::UnknownTrack { track })?
            .kind();
        if guide && kind != TrackKind::Audio {
            return Err(Error::WrongTrackKind {
                track,
                kind,
                expected: TrackKind::Audio,
            });
        }
        self.set_track(track, Setting::Guide(guide))
    }
}

#[cfg(test)]
mod tests {
    use crate::clip::ClipSound;
    use crate::editor::tests::{editor, placed};

    use super::*;

    #[test]
    fn solo_and_pan_undo_to_the_previous_value_and_redo() -> Result<(), Error> {
        let mut editor = editor()?;
        let music = editor.add_track(TrackKind::Audio, "Musique")?;
        let left = Pan::new(-70).unwrap_or_default();
        editor.set_solo(music, true)?;
        editor.set_track_pan(music, left)?;
        editor.set_track_pan(music, left)?;
        let read = |editor: &Editor| {
            let track = editor.timeline().track(music);
            track.map(|track| (track.solo, track.pan.value()))
        };
        assert_eq!(read(&editor), Some((true, -70)));
        editor.undo()?;
        assert_eq!(
            read(&editor),
            Some((true, 0)),
            "le même deux fois, un seul pas"
        );
        editor.undo()?;
        assert_eq!(read(&editor), Some((false, 0)));
        editor.redo()?;
        assert_eq!(read(&editor), Some((true, 0)));
        let unknown: TrackId = editor.fresh()?;
        assert_eq!(
            editor.set_solo(unknown, true),
            Err(Error::UnknownTrack { track: unknown })
        );
        Ok(())
    }

    #[test]
    fn a_duck_is_one_step_of_history_and_refused_under_itself_or_nothing() -> Result<(), Error> {
        let mut editor = editor()?;
        let voice = editor.add_track(TrackKind::Audio, "Voix")?;
        let music = editor.add_track(TrackKind::Audio, "Musique")?;
        let duck = |under| Duck {
            under,
            depth: crate::level::Level::new(12).unwrap_or_else(|_| unreachable!()),
        };
        editor.set_duck(music, Some(duck(voice)))?;
        let read = |editor: &Editor| editor.timeline().track(music).and_then(|t| t.duck);
        assert_eq!(read(&editor), Some(duck(voice)));
        editor.undo()?;
        assert_eq!(read(&editor), None);
        assert_eq!(
            editor.set_duck(music, Some(duck(music))),
            Err(Error::SelfDuck { track: music })
        );
        let unknown: TrackId = editor.fresh()?;
        assert_eq!(
            editor.set_duck(music, Some(duck(unknown))),
            Err(Error::UnknownTrack { track: unknown })
        );
        Ok(())
    }

    #[test]
    fn a_clip_pan_is_one_step_of_history() -> Result<(), Error> {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        let right = Pan::new(40).unwrap_or_default();
        editor.set_sound(clip.id, ClipSound::Pan(right))?;
        let read = |editor: &Editor| editor.timeline().clip(clip.id).map(|(_, c)| c.pan);
        assert_eq!(read(&editor), Some(right));
        editor.undo()?;
        assert_eq!(read(&editor), Some(Pan::CENTER));
        Ok(())
    }

    #[test]
    fn a_guide_is_one_step_of_history_and_only_an_audio_track_takes_it() -> Result<(), Error> {
        let mut editor = editor()?;
        let tiktok = editor.add_track(TrackKind::Audio, "Son tendance")?;
        let video = editor.add_track(TrackKind::Video, "Image")?;
        editor.set_guide(tiktok, true)?;
        let read = |editor: &Editor| editor.timeline().track(tiktok).map(|t| t.guide);
        assert_eq!(read(&editor), Some(true));
        editor.undo()?;
        assert_eq!(read(&editor), Some(false));
        assert_eq!(
            editor.set_guide(video, true),
            Err(Error::WrongTrackKind {
                track: video,
                kind: TrackKind::Video,
                expected: TrackKind::Audio,
            })
        );
        Ok(())
    }
}
