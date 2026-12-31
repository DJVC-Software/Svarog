//! La preuve sur l'état entier de ce que chaque écriture de la timeline
//! garde pas à pas : les pistes, distinctes, les marqueurs, les régions,
//! l'index par identifiant qui reflète les pistes, et les groupes de liens,
//! dont chaque membre est posé sur une piste à lui.
//!
//! Les opérations l'appellent en `debug_assert` ; en release, les invariants
//! reposent sur elles seules. Elle juge aussi un état écrit hors des
//! opérations : la relecture d'un fichier (`serialize.rs`) l'appelle pour de
//! bon, et `validate` rapporte toutes les fautes là où elle rend la
//! première. Une opération retire un clip pour le reposer — rogné,
//! déplacé, scindé — : entre les deux, si le clip est lié, son groupe
//! nomme un clip absent, et les écritures d'entre-deux — `take_clip`,
//! `add_clip`, le recul de `shift`, l'avance de `remove` — ne prouvent que
//! ce qui tient sans les liens ([`Timeline::check_placement`]) ; chaque
//! opération prouve tout à la fin.

use std::collections::BTreeSet;

use crate::error::Error;
use crate::timeline::Timeline;
use crate::track::Track;

impl Timeline {
    /// Chaque piste tient les siens, aucun identifiant de piste, de marqueur
    /// ni de région n'est porté deux fois, l'index par identifiant place
    /// chaque clip là où sa piste le porte, rien d'autre, et chaque groupe
    /// de liens a au moins deux membres, tous posés, chacun sur une piste
    /// différente, son index inverse le reflétant.
    ///
    /// # Errors
    ///
    /// La première faute, dans cet ordre : celle d'une piste
    /// ([`Track::check_invariants`]), [`Error::DuplicateTrack`],
    /// [`Error::DuplicateMarker`], [`Error::DuplicateRegion`],
    /// [`Error::ClipIndexMismatch`], puis celle d'un groupe de liens
    /// ([`LinkError::TooFewMembers`](crate::LinkError::TooFewMembers),
    /// [`Error::UnknownClip`],
    /// [`LinkError::SameTrackLink`](crate::LinkError::SameTrackLink),
    /// [`LinkError::LinkIndexMismatch`](crate::LinkError::LinkIndexMismatch)).
    pub fn check_invariants(&self) -> Result<(), Error> {
        self.check_placement()?;
        self.links.check(&self.index)
    }

    /// [`Timeline::check_invariants`] sans les groupes de liens : ce qu'une
    /// écriture d'entre-deux garde, un membre lié retiré et pas encore
    /// reposé.
    ///
    /// # Errors
    ///
    /// Celles de [`Timeline::check_invariants`] hors des groupes de liens.
    pub(super) fn check_placement(&self) -> Result<(), Error> {
        self.tracks.iter().try_for_each(Track::check_invariants)?;
        self.check_tracks_distinct()?;
        self.markers.check_invariants()?;
        self.regions.check_invariants()?;
        self.index.check(&self.tracks)
    }

    /// Aucun identifiant de piste n'est porté deux fois : ce que la lecture
    /// sans règles (`serialize`) garde aussi, `validate` ne le rapportant
    /// pas.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateTrack`] nommant le premier identifiant porté deux
    /// fois, dans l'ordre d'empilement.
    pub(super) fn check_tracks_distinct(&self) -> Result<(), Error> {
        let mut seen = BTreeSet::new();
        if let Some(twin) = self.tracks.iter().find(|track| !seen.insert(track.id())) {
            return Err(Error::DuplicateTrack { id: twin.id() });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use crate::clip::Clip;
    use crate::ids::{ClipId, TrackId};
    use crate::timecode::Timecode;
    use crate::timeline::tests::{placed, seconds_at, settings, timeline};
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    fn track_mut(timeline: &mut Timeline, id: TrackId) -> Result<&mut Track, Error> {
        timeline
            .track_mut(id)
            .ok_or(Error::UnknownTrack { track: id })
    }

    #[test]
    fn check_invariants_detects_a_clip_posed_on_the_track_behind_the_index() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = placed(&mut timeline, 0, 1)?;
        let stranger = seconds_at(&mut timeline, 5, 1)?;
        track_mut(&mut timeline, video)?.add_clip(stranger.clone())?;
        let error = timeline.check_invariants();
        assert_eq!(error, Err(Error::ClipIndexMismatch { clip: stranger.id }));
        assert_eq!(
            error.map_err(|error| error.to_string()),
            Err(
                "clip ClipId(3) : l'index par identifiant et les pistes se contredisent".to_owned()
            )
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_clip_taken_from_the_track_behind_the_index() -> TestResult {
        let mut timeline = timeline()?;
        let (video, clip) = placed(&mut timeline, 0, 1)?;
        assert_eq!(
            track_mut(&mut timeline, video)?.remove_clip_at(clip.position),
            Some(clip.clone())
        );
        assert_eq!(
            timeline.check_invariants(),
            Err(Error::ClipIndexMismatch { clip: clip.id })
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_track_replaced_wholesale() -> TestResult {
        let mut timeline = timeline()?;
        let (video, clip) = placed(&mut timeline, 0, 1)?;
        timeline.check_invariants()?;
        // Construite de la même façon, l'autre timeline nomme pareil : même
        // piste, même clip, mais posé ailleurs.
        let mut alike = Timeline::new(settings()?);
        let (twin, elsewhere) = placed(&mut alike, 3, 1)?;
        let replacement = alike
            .remove_track(twin)
            .ok_or(Error::UnknownTrack { track: twin })?;
        assert_eq!((replacement.id(), elsewhere.id), (video, clip.id));
        *track_mut(&mut timeline, video)? = replacement;
        assert_eq!(
            timeline.check_invariants(),
            Err(Error::ClipIndexMismatch { clip: clip.id }),
            "l'index le place en 0, la piste en 3"
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_two_tracks_under_one_identifier() -> TestResult {
        let mut timeline = timeline()?;
        let video = timeline.add_track(TrackKind::Video, "V1")?;
        let audio = timeline.add_track(TrackKind::Audio, "A1")?;
        timeline.check_invariants()?;
        // Une piste vide sous l'identifiant d'une autre : rien dans l'index
        // ne peut le voir, seule la règle des pistes le peut.
        timeline
            .tracks
            .push(Track::new(video, TrackKind::Audio, "A2"));
        let error = timeline.check_invariants();
        assert_eq!(error, Err(Error::DuplicateTrack { id: video }));
        assert_eq!(
            error.map_err(|error| error.to_string()),
            Err("piste TrackId(0) déjà présente".to_owned())
        );
        assert_ne!(video, audio, "les pistes de la timeline restent distinctes");
        Ok(())
    }

    /// Une écriture de la timeline, tirée au sort. Les instants sont des
    /// secondes entières dans une plage étroite pour que les clips soient
    /// souvent refusés pour chevauchement.
    #[derive(Debug, Clone, Copy)]
    enum Op {
        AddTrack,
        RemoveTrack { pick: usize },
        AddClip { pick: usize, at: i64, seconds: i64 },
        RemoveClip { pick: usize },
    }

    fn any_op() -> impl Strategy<Value = Op> {
        prop_oneof![
            1 => Just(Op::AddTrack),
            1 => (0..4usize).prop_map(|pick| Op::RemoveTrack { pick }),
            6 => (0..4usize, 0..12i64, 1..=3i64)
                .prop_map(|(pick, at, seconds)| Op::AddClip { pick, at, seconds }),
            3 => (0..16usize).prop_map(|pick| Op::RemoveClip { pick }),
        ]
    }

    fn nth_track(timeline: &Timeline, pick: usize) -> Option<TrackId> {
        let tracks = timeline.tracks();
        tracks.get(pick % tracks.len().max(1)).map(Track::id)
    }

    /// Les clips posés, relus sur les pistes, jamais dans l'index.
    fn placed_clips(timeline: &Timeline) -> BTreeMap<ClipId, (TrackId, Timecode)> {
        let mut seen = BTreeMap::new();
        for track in timeline.tracks() {
            for (start, clip) in track.clips() {
                seen.insert(clip.id, (track.id(), *start));
            }
        }
        seen
    }

    /// Applique `op` ; un refus prévu par la règle laisse la timeline telle
    /// quelle, tout autre échec est une faute.
    fn apply(timeline: &mut Timeline, op: Op) -> TestResult {
        match op {
            Op::AddTrack => timeline.add_track(TrackKind::Video, "V").map(|_| ()),
            Op::RemoveTrack { pick } => {
                if let Some(id) = nth_track(timeline, pick) {
                    timeline.remove_track(id);
                }
                Ok(())
            }
            Op::AddClip { pick, at, seconds } => {
                let clip = seconds_at(timeline, at, seconds)?;
                let Some(track) = nth_track(timeline, pick) else {
                    return Ok(());
                };
                match timeline.add_clip(track, clip) {
                    Ok(()) | Err(Error::Overlap { .. }) => Ok(()),
                    Err(other) => Err(other),
                }
            }
            Op::RemoveClip { pick } => {
                let placed: Vec<ClipId> = placed_clips(timeline).into_keys().collect();
                if let Some(id) = placed.get(pick % placed.len().max(1)) {
                    let removed: Option<Clip> = timeline.remove_clip(*id);
                    assert_eq!(removed.map(|clip| clip.id), Some(*id));
                }
                Ok(())
            }
        }
    }

    proptest! {
        #[test]
        fn the_index_mirrors_the_tracks_after_any_sequence(
            ops in prop::collection::vec(any_op(), 0..64)
        ) {
            let mut timeline = timeline()?;
            timeline.add_track(TrackKind::Video, "V1")?;
            for op in ops {
                apply(&mut timeline, op)?;
                // Oracle indépendant de `check` : l'index, relu tel quel,
                // est exactement ce que les pistes portent.
                let mirrored: BTreeMap<ClipId, (TrackId, Timecode)> = timeline
                    .index
                    .entries()
                    .map(|(id, placement)| (id, (placement.track, placement.start)))
                    .collect();
                prop_assert_eq!(mirrored, placed_clips(&timeline));
                prop_assert_eq!(timeline.check_invariants(), Ok(()));
            }
        }
    }
}
