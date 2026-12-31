//! Les deux seules écritures de clips dans la timeline : poser sur une
//! piste, retirer par identifiant.
//!
//! Chacune écrit la piste et l'index par identifiant dans le même
//! mouvement ; un refus de la piste laisse l'index tel quel. Les opérations
//! de montage (SV-032 à SV-037) se composent de ces deux-là. Retirer se
//! joue en deux temps : `take_clip` ôte le clip de sa piste et de l'index,
//! ce que les opérations font pour le reposer — rogné, déplacé, scindé —,
//! et `remove_clip` le retire pour de bon, ce qui le fait quitter son
//! groupe de liens (SV-038).

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timeline::Timeline;
use crate::timeline::index::Placement;

impl Timeline {
    /// Pose `clip` à sa `position` sur la piste `track`.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::DuplicateClip`] si un clip de la timeline porte déjà celui de
    /// `clip` ; [`GridError::OffFrame`](crate::GridError::OffFrame) si sa
    /// position ou sa fin tombe entre deux trames ; puis ce que la piste
    /// refuse : [`Error::Overlap`], [`Error::ZeroSpeed`],
    /// [`Error::Overflow`].
    pub fn add_clip(&mut self, track: TrackId, clip: Clip) -> Result<(), Error> {
        // La fin est dérivée — position, durée de source et vitesse — et
        // non gardée (`clip.rs`) : ne juger que la position laisserait la
        // borne suivante hors trame, c'est-à-dire le défaut même que ce
        // ticket ferme (SV-266).
        self.on_grid(clip.position)?;
        self.on_grid(clip.timeline_range()?.end())?;
        self.place(track, clip)
    }

    /// [`Timeline::add_clip`] sans la règle de la trame : l'écriture que
    /// les opérations composées font d'un clip **déjà jugé**.
    ///
    /// Chacune juge son propre instant à son entrée, avant de rien écrire
    /// (`frames.rs`) ; refaire le contrôle ici le ferait tomber au milieu
    /// d'une opération, qui aurait alors écrit une partie de son plan.
    /// C'est aussi ce qui laisse une timeline relue hors trame se monter :
    /// ses bornes restent où elles sont, et [`Timeline::validate`] les
    /// nomme encore.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`], [`Error::DuplicateClip`], puis ce que la
    /// piste refuse.
    pub(super) fn place(&mut self, track: TrackId, clip: Clip) -> Result<(), Error> {
        let at = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        if self.index.contains(clip.id) {
            return Err(Error::DuplicateClip { id: clip.id });
        }
        let (id, start) = (clip.id, clip.position);
        self.tracks[at].add_clip(clip)?;
        self.index.insert(id, Placement { track, start });
        // Sans les liens : une opération qui repose plusieurs clips — un
        // slide, ses voisins — en a encore un membre lié ôté quand elle
        // pose le premier ; poser un clip ne peut rien défaire d'un lien.
        debug_assert_eq!(self.check_placement(), Ok(()));
        Ok(())
    }

    /// Retire le clip `id`, où qu'il soit, et le rend avec les transitions
    /// posées sur ses deux coupes ; `None` s'il n'est sur aucune piste. Un
    /// clip lié quitte son groupe, qui se dissout s'il n'en reste qu'un.
    ///
    /// O(log n) : l'index donne la piste et l'instant de début, la piste
    /// retire par cette clé.
    pub fn remove_clip(&mut self, id: ClipId) -> Option<Clip> {
        let clip = self.take_clip(id)?;
        self.links.leave(id);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Some(clip)
    }

    /// Ôte le clip `id` de sa piste et de l'index, pour le reposer : son
    /// groupe de liens le garde. C'est l'écriture d'entre-deux des
    /// opérations qui rognent, déplacent ou scindent ; ce qui part pour de
    /// bon passe par [`Timeline::remove_clip`].
    pub(super) fn take_clip(&mut self, id: ClipId) -> Option<Clip> {
        let placement = self.index.remove(id)?;
        // L'entrée a été écrite par `add_clip` sur une piste présente, et
        // `remove_track` retire les entrées de ses clips : la piste est là,
        // et le clip y commence à cet instant. Sinon, l'état a été écrit hors
        // des opérations, et `check_invariants` le dit.
        let clip = self
            .position_of(placement.track)
            .and_then(|at| self.tracks[at].remove_clip_at(placement.start));
        // Sans les liens : un membre ôté pour être reposé manque à son
        // groupe jusqu'à la pose.
        debug_assert_eq!(self.check_placement(), Ok(()));
        clip
    }
}

#[cfg(test)]
mod tests {
    use crate::timecode::Timecode;
    use crate::timeline::tests::{placed, seconds_at, timeline};
    use crate::track::TrackKind;
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn add_clip_places_the_clip_on_the_named_track_only() -> TestResult {
        let mut timeline = timeline()?;
        let (video, clip) = placed(&mut timeline, 1, 2)?;
        let audio = timeline.add_track(TrackKind::Audio, "A1")?;
        let at = Timecode::new(2, 1)?;
        assert_eq!(
            timeline.track(video).and_then(|track| track.clip_at(at)),
            Some(&clip)
        );
        assert_eq!(
            timeline.track(audio).and_then(|track| track.clip_at(at)),
            None
        );
        timeline.check_invariants()
    }

    #[test]
    fn add_clip_refuses_an_unknown_track() -> TestResult {
        let mut timeline = timeline()?;
        let unknown: TrackId = timeline.fresh()?;
        let clip = seconds_at(&mut timeline, 0, 1)?;
        let refused = timeline.add_clip(unknown, clip.clone());
        assert_eq!(refused, Err(Error::UnknownTrack { track: unknown }));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("piste TrackId(0) inconnue".to_owned())
        );
        assert_eq!(
            timeline.remove_clip(clip.id),
            None,
            "rien n'est écrit sur refus"
        );
        Ok(())
    }

    #[test]
    fn add_clip_refuses_an_identifier_already_placed_even_on_another_track() -> TestResult {
        let mut timeline = timeline()?;
        let (_, placed_clip) = placed(&mut timeline, 0, 1)?;
        let other = timeline.add_track(TrackKind::Video, "V2")?;
        let mut twin = seconds_at(&mut timeline, 5, 1)?;
        twin.id = placed_clip.id;
        let refused = timeline.add_clip(other, twin);
        assert_eq!(refused, Err(Error::DuplicateClip { id: placed_clip.id }));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(1) déjà présent".to_owned())
        );
        assert_eq!(
            timeline.track(other).map(|track| track.clips().len()),
            Some(0),
            "rien n'est écrit sur refus"
        );
        assert_eq!(
            timeline.remove_clip(placed_clip.id),
            Some(placed_clip),
            "le premier reste"
        );
        timeline.check_invariants()
    }

    #[test]
    fn a_refusal_by_the_track_leaves_the_index_untouched() -> TestResult {
        let mut timeline = timeline()?;
        let (video, first) = placed(&mut timeline, 0, 2)?;
        let overlapping = seconds_at(&mut timeline, 1, 1)?;
        assert_eq!(
            timeline.add_clip(video, overlapping.clone()),
            Err(Error::Overlap {
                track: video,
                a: first.id,
                b: overlapping.id,
            })
        );
        assert_eq!(timeline.remove_clip(overlapping.id), None, "pas indexé");
        let elsewhere = timeline.add_track(TrackKind::Video, "V2")?;
        timeline.add_clip(elsewhere, overlapping.clone())?;
        assert_eq!(timeline.remove_clip(overlapping.id), Some(overlapping));
        timeline.check_invariants()
    }

    #[test]
    fn remove_clip_finds_the_clip_by_id_on_any_track_with_its_transitions() -> TestResult {
        let mut timeline = timeline()?;
        placed(&mut timeline, 0, 1)?;
        let (video, first) = placed(&mut timeline, 0, 1)?;
        let second = seconds_at(&mut timeline, 1, 1)?;
        timeline.add_clip(video, second.clone())?;
        let cut = Timecode::new(1, 1)?;
        let fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        timeline
            .track_mut(video)
            .ok_or(Error::UnknownTrack { track: video })?
            .set_transition(cut, fade)?;
        assert_eq!(timeline.remove_clip(second.id), Some(second.clone()));
        let track = timeline
            .track(video)
            .ok_or(Error::UnknownTrack { track: video })?;
        assert_eq!(track.clip_at(second.position), None);
        assert_eq!(track.clip_at(first.position), Some(&first), "l'autre reste");
        assert_eq!(
            track.transition_at(cut),
            None,
            "la coupe est partie avec lui"
        );
        assert_eq!(
            timeline.remove_clip(second.id),
            None,
            "un retrait ne se rejoue pas"
        );
        let unknown: ClipId = timeline.fresh()?;
        assert_eq!(timeline.remove_clip(unknown), None);
        timeline.check_invariants()
    }
}
