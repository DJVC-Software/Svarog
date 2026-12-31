//! L'index par identifiant de clip : où chaque clip est posé.
//!
//! Les pistes indexent leurs clips par instant de début ; retrouver un clip
//! par son identifiant y coûterait un parcours. Cette table donne la piste
//! et l'instant de début en O(log n), et les opérations par identifiant
//! (retrait ici, `split`, `trim`, `move` ensuite) finissent dans l'index de
//! la piste, en O(log n) aussi. Elle est écrite par les seules opérations
//! de la timeline, jamais reconstruite — sauf depuis des pistes reçues
//! entières, relues d'un fichier (`serialize`) ou remises par
//! l'historique (`snapshot`), où elle se rebâtit d'un coup
//! ([`ClipIndex::of`]). [`Timeline::located`] est ce que les opérations
//! par identifiant en lisent : le clip tel que sa piste le porte, et le
//! rang de la piste, que l'opération peut écrire ; [`Timeline::clip`] le
//! rend en lecture hors du crate.

use std::collections::BTreeMap;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;

/// Où un clip est posé : sa piste et son instant de début, la clé de
/// l'index de la piste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placement {
    pub(super) track: TrackId,
    pub(super) start: Timecode,
}

/// Identifiant de clip vers son emplacement.
#[derive(Debug, Default)]
pub(crate) struct ClipIndex {
    by_id: BTreeMap<ClipId, Placement>,
}

/// Un clip posé, retrouvé par son identifiant : le rang de sa piste, et le
/// clip tel que la piste le porte.
pub(super) struct Located {
    pub(super) rank: usize,
    pub(super) whole: Clip,
}

impl Timeline {
    /// Le clip `clip` et le rang de sa piste, verrouillée ou non : ce que
    /// `split` lit, qui ne juge pas le verrou.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant.
    pub(super) fn placed_clip(&self, clip: ClipId) -> Result<Located, Error> {
        let placement = self.index.get(clip).ok_or(Error::UnknownClip { clip })?;
        // L'entrée a été écrite par `add_clip` sur une piste présente, où le
        // clip commence à cet instant ; sinon, l'état a été écrit hors des
        // opérations, et `check_invariants` le dit.
        let mismatch = || Error::ClipIndexMismatch { clip };
        let rank = self.position_of(placement.track).ok_or_else(mismatch)?;
        let whole = self.tracks[rank]
            .clips()
            .get(&placement.start)
            .ok_or_else(mismatch)?
            .clone();
        Ok(Located { rank, whole })
    }

    /// Le clip posé sous l'identifiant `clip` et la piste qui le porte, ou
    /// `None` s'il n'est pas posé.
    ///
    /// O(log n) par l'index, là où un parcours des pistes coûterait O(n) :
    /// c'est ce qu'un adaptateur lit d'un clip nommé avant d'y écrire
    /// (SV-273).
    #[must_use]
    pub fn clip(&self, clip: ClipId) -> Option<(TrackId, &Clip)> {
        let placement = self.index.get(clip)?;
        let found = self.track(placement.track)?.clips().get(&placement.start)?;
        Some((placement.track, found))
    }

    /// La piste qui porte le clip `clip`, s'il est posé : ce que
    /// l'historique garde d'une piste avant d'y écrire.
    pub(crate) fn track_of(&self, clip: ClipId) -> Option<TrackId> {
        self.index.get(clip).map(|placement| placement.track)
    }

    /// Le clip `clip` et le rang de sa piste, que l'opération peut écrire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si sa piste est verrouillée.
    pub(super) fn located(&self, clip: ClipId) -> Result<Located, Error> {
        let located = self.placed_clip(clip)?;
        let track = &self.tracks[located.rank];
        if track.locked {
            return Err(Error::TrackLocked { track: track.id() });
        }
        Ok(located)
    }
}

impl ClipIndex {
    /// L'index de `tracks` reçues entières, chaque clip à sa place.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateClip`] si deux clips, sur une piste ou sur deux,
    /// portent le même identifiant : ce que `add_clip` aurait refusé.
    pub(super) fn of(tracks: &[Track]) -> Result<Self, Error> {
        let mut index = Self::default();
        for track in tracks {
            for (start, clip) in track.clips() {
                if index.contains(clip.id) {
                    return Err(Error::DuplicateClip { id: clip.id });
                }
                let placement = Placement {
                    track: track.id(),
                    start: *start,
                };
                index.insert(clip.id, placement);
            }
        }
        Ok(index)
    }

    pub(super) fn contains(&self, id: ClipId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// Où `id` est posé, s'il l'est.
    pub(super) fn get(&self, id: ClipId) -> Option<Placement> {
        self.by_id.get(&id).copied()
    }

    /// Note l'emplacement de `id`, nouveau ou déplacé : pour un clip qui
    /// arrive, l'appelant a vérifié qu'il n'y était pas.
    pub(super) fn insert(&mut self, id: ClipId, placement: Placement) {
        self.by_id.insert(id, placement);
    }

    pub(super) fn remove(&mut self, id: ClipId) -> Option<Placement> {
        self.by_id.remove(&id)
    }

    /// L'index tel quel, pour l'oracle du test de propriété.
    #[cfg(test)]
    pub(super) fn entries(&self) -> impl Iterator<Item = (ClipId, Placement)> {
        self.by_id.iter().map(|(id, placement)| (*id, *placement))
    }

    /// Oublie tous les clips de `track`, qui quitte la timeline.
    pub(super) fn forget_track(&mut self, track: &Track) {
        for clip in track.clips().values() {
            self.by_id.remove(&clip.id);
        }
    }

    /// Chaque clip posé est indexé à sa place, et chaque entrée désigne un
    /// clip posé : une bijection entre l'index et les pistes.
    ///
    /// # Errors
    ///
    /// [`Error::ClipIndexMismatch`] nommant le premier clip, piste par piste
    /// puis par instant de début, que l'index ne place pas là où il est ;
    /// puis la première entrée, par identifiant croissant, qui ne désigne
    /// aucun clip.
    pub(super) fn check(&self, tracks: &[Track]) -> Result<(), Error> {
        for track in tracks {
            for (start, clip) in track.clips() {
                let placement = Placement {
                    track: track.id(),
                    start: *start,
                };
                if self.by_id.get(&clip.id) != Some(&placement) {
                    return Err(Error::ClipIndexMismatch { clip: clip.id });
                }
            }
        }
        for (id, placement) in &self.by_id {
            let placed = tracks
                .iter()
                .find(|track| track.id() == placement.track)
                .and_then(|track| track.clips().get(&placement.start));
            if placed.map(|clip| clip.id) != Some(*id) {
                return Err(Error::ClipIndexMismatch { clip: *id });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::timeline::tests::{placed, seconds_at, timeline};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn a_placed_clip_is_read_by_its_id_with_the_track_that_carries_it() -> TestResult {
        let mut timeline = timeline()?;
        let (first_track, first) = placed(&mut timeline, 0, 2)?;
        let (second_track, second) = placed(&mut timeline, 3, 1)?;
        assert_ne!(first_track, second_track);
        assert_eq!(timeline.clip(first.id), Some((first_track, &first)));
        assert_eq!(timeline.clip(second.id), Some((second_track, &second)));
        Ok(())
    }

    /// Le clip est lu à l'instant que l'index note, et non comme le premier
    /// de sa piste : le second d'une piste qui en porte deux est le sien.
    /// Retiré, il n'est plus lu.
    #[test]
    fn of_two_clips_on_one_track_each_is_read_at_its_own_place() -> TestResult {
        let mut timeline = timeline()?;
        let (track, first) = placed(&mut timeline, 0, 2)?;
        let second = seconds_at(&mut timeline, 3, 1)?;
        timeline.add_clip(track, second.clone())?;
        assert_eq!(timeline.clip(second.id), Some((track, &second)));
        assert_eq!(timeline.clip(first.id), Some((track, &first)));
        assert_eq!(timeline.remove_clip(second.id), Some(second.clone()));
        assert_eq!(timeline.clip(second.id), None);
        Ok(())
    }
}
