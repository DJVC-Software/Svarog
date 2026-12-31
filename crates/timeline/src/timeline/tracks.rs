//! Les pistes de la timeline : ajouter, retrouver, retirer.
//!
//! Les pistes sont un `Vec` dans l'ordre d'empilement, retrouvées par
//! identifiant en O(p) pour `p` pistes : une timeline en compte quelques
//! unes, pas dix mille. Une piste retirée emporte ses clips, que l'index par
//! identifiant oublie avec elle et qui quittent leur groupe de liens.

use crate::error::{Error, NameError};
use crate::ids::TrackId;
use crate::timeline::Timeline;
use crate::track::{Track, TrackKind};

impl Timeline {
    /// Les pistes, dans l'ordre d'empilement : la première est au fond.
    #[must_use]
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Piste `id`, s'il y en a une.
    #[must_use]
    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.position_of(id).map(|at| &self.tracks[at])
    }

    /// La piste qui porte exactement le nom `name` (SV-430) : un agent
    /// nomme « Voix » plutôt que de relire un identifiant.
    ///
    /// La comparaison est exacte, casse et espaces compris : une piste
    /// devinée serait pire qu'un refus qui liste ce qui existe.
    ///
    /// # Errors
    ///
    /// [`NameError::UnknownTrackName`] si aucune piste ne le porte ;
    /// [`NameError::AmbiguousTrackName`] si plusieurs le portent.
    pub fn track_named(&self, name: &str) -> Result<TrackId, Error> {
        let named: Vec<TrackId> = self
            .tracks
            .iter()
            .filter(|track| track.name == name)
            .map(Track::id)
            .collect();
        match named.as_slice() {
            [one] => Ok(*one),
            [] => Err(NameError::UnknownTrackName {
                name: name.to_owned(),
            }
            .into()),
            _ => Err(NameError::AmbiguousTrackName {
                name: name.to_owned(),
                tracks: named,
            }
            .into()),
        }
    }

    /// Piste `id` en écriture, s'il y en a une : nom, muet, verrou,
    /// transitions, calques.
    ///
    /// Les clips ne s'écrivent pas par ici mais par [`Timeline::add_clip`]
    /// et [`Timeline::remove_clip`], qui tiennent l'index par identifiant ;
    /// remplacer la piste entière (`*track = …`) n'est pas une opération du
    /// domaine, et [`Timeline::check_invariants`] le détecte.
    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.position_of(id).map(|at| &mut self.tracks[at])
    }

    /// Ajoute une piste vide au sommet de la pile et rend son identifiant,
    /// tiré du générateur de la timeline.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants.
    pub fn add_track(
        &mut self,
        kind: TrackKind,
        name: impl Into<String>,
    ) -> Result<TrackId, Error> {
        let id = self.ids.fresh()?;
        self.tracks.push(Track::new(id, kind, name));
        Ok(id)
    }

    /// Retire la piste `id` et la rend avec ses clips ; `None` s'il n'y en a
    /// pas. Les pistes au-dessus descendent d'un rang, et chaque clip
    /// retiré quitte son groupe de liens.
    pub fn remove_track(&mut self, id: TrackId) -> Option<Track> {
        let at = self.position_of(id)?;
        let track = self.tracks.remove(at);
        self.index.forget_track(&track);
        self.links.forget_track(&track);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Some(track)
    }

    /// Rang de la piste `id` dans la pile.
    pub(super) fn position_of(&self, id: TrackId) -> Option<usize> {
        self.tracks.iter().position(|track| track.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use crate::timecode::Timecode;
    use crate::timeline::tests::{placed, seconds_at, timeline};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn a_track_is_found_by_its_exact_name() -> TestResult {
        let mut timeline = timeline()?;
        timeline.add_track(TrackKind::Video, "Vidéo")?;
        let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
        assert_eq!(timeline.track_named("Voix")?, voice);
        Ok(())
    }

    #[test]
    fn a_name_no_track_carries_is_refused() -> TestResult {
        let mut timeline = timeline()?;
        timeline.add_track(TrackKind::Audio, "Voix")?;
        assert_eq!(
            timeline.track_named("voix"),
            Err(NameError::UnknownTrackName {
                name: "voix".to_owned()
            }
            .into())
        );
        Ok(())
    }

    #[test]
    fn a_name_two_tracks_carry_is_refused_with_both() -> TestResult {
        let mut timeline = timeline()?;
        let first = timeline.add_track(TrackKind::Audio, "Voix")?;
        let second = timeline.add_track(TrackKind::Audio, "Voix")?;
        let refused = NameError::AmbiguousTrackName {
            name: "Voix".to_owned(),
            tracks: vec![first, second],
        };
        assert_eq!(timeline.track_named("Voix"), Err(refused.into()));
        Ok(())
    }

    #[test]
    fn add_track_stacks_in_order_with_fresh_identifiers() -> TestResult {
        let mut timeline = timeline()?;
        let video = timeline.add_track(TrackKind::Video, "V1")?;
        let audio = timeline.add_track(TrackKind::Audio, "A1")?;
        assert_ne!(video, audio);
        let seen: Vec<(TrackId, TrackKind, &str)> = timeline
            .tracks()
            .iter()
            .map(|track| (track.id(), track.kind(), track.name.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (video, TrackKind::Video, "V1"),
                (audio, TrackKind::Audio, "A1")
            ]
        );
        timeline.check_invariants()
    }

    #[test]
    fn track_and_track_mut_find_a_track_by_id_and_nothing_else() -> TestResult {
        let mut timeline = timeline()?;
        let video = timeline.add_track(TrackKind::Video, "V1")?;
        let audio = timeline.add_track(TrackKind::Audio, "A1")?;
        assert_eq!(timeline.track(audio).map(Track::id), Some(audio));
        let found = timeline
            .track_mut(video)
            .ok_or(Error::UnknownTrack { track: video })?;
        found.muted = true;
        found.name = "Caméra".to_owned();
        assert_eq!(
            timeline.track(video).map(|track| track.name.as_str()),
            Some("Caméra")
        );
        assert_eq!(timeline.track(video).map(|track| track.muted), Some(true));
        assert_eq!(timeline.track(audio).map(|track| track.muted), Some(false));
        let unknown: TrackId = timeline.fresh()?;
        assert!(timeline.track(unknown).is_none());
        assert!(timeline.track_mut(unknown).is_none());
        Ok(())
    }

    #[test]
    fn remove_track_gives_it_back_with_its_clips_and_forgets_them() -> TestResult {
        let mut timeline = timeline()?;
        let (first, _) = placed(&mut timeline, 0, 1)?;
        let (doomed, clip) = placed(&mut timeline, 0, 5)?;
        let (last, _) = placed(&mut timeline, 0, 2)?;
        let removed = timeline
            .remove_track(doomed)
            .ok_or(Error::UnknownTrack { track: doomed })?;
        assert_eq!(removed.id(), doomed);
        assert_eq!(removed.clip_at(clip.position), Some(&clip));
        let kept: Vec<TrackId> = timeline.tracks().iter().map(Track::id).collect();
        assert_eq!(kept, [first, last], "les autres descendent d'un rang");
        assert_eq!(timeline.duration(), Timecode::new(2, 1)?);
        assert_eq!(
            timeline.remove_clip(clip.id),
            None,
            "l'index a oublié le clip avec sa piste"
        );
        assert_eq!(
            timeline.remove_track(doomed),
            None,
            "un retrait ne se rejoue pas"
        );
        // L'identifiant reste libre pour un clip neuf : rien n'est resté.
        let again = timeline.add_track(TrackKind::Video, "V")?;
        let mut same_id = seconds_at(&mut timeline, 0, 1)?;
        same_id.id = clip.id;
        timeline.add_clip(again, same_id)?;
        timeline.check_invariants()
    }
}
