//! Ce que l'historique (`editor`) garde d'une timeline pour y revenir
//! quand l'inverse exact d'une opération ne se calcule pas simplement :
//! des pistes telles qu'elles étaient, et les groupes de liens.
//!
//! Deux étendues : les pistes nommées, remises chacune à la place de celle
//! qui porte son identifiant — ce qu'une opération sur une seule piste
//! coûte, O(k) pour ses k clips, transitions et calques —, ou la pile
//! entière, remise telle quelle, pistes retirées comprises — O(n) sur toute
//! la timeline, ce que coûtent une opération propagée aux membres liés,
//! un ripple de toutes les pistes et le retrait d'une piste. Les liens
//! sont toujours de la partie : petits, et un clip qui part quitte son
//! groupe. Remettre rend ce qui était là juste avant, de quoi refaire.
//!
//! Le générateur d'identifiants n'en fait pas partie : un identifiant servi
//! ne ressert jamais (`ids.rs`), même après un retour en arrière, et
//! refaire une opération défaite ne tire aucun identifiant — elle remet
//! l'état d'après, gardé de la même façon. Les marqueurs et les régions
//! non plus : aucune opération sur les pistes ne les touche.

use crate::error::Error;
use crate::ids::TrackId;
use crate::timeline::Timeline;
use crate::timeline::index::{ClipIndex, Placement};
use crate::timeline::links::Links;
use crate::track::Track;

/// Des pistes et les liens, clonés : ce qu'un retour en arrière remet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    tracks: Vec<Track>,
    links: Links,
    scope: Scope,
}

/// Ce que les pistes de l'instantané remplacent à la remise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Chacune remplace la piste qui porte son identifiant.
    Named,
    /// Elles remplacent la pile entière, dans l'ordre.
    All,
}

impl Timeline {
    /// Les pistes qui portent les identifiants de `tracks` — les autres
    /// identifiants sont ignorés, une liste vide ne garde que les liens —
    /// et les liens, clonés.
    pub(crate) fn snapshot(&self, tracks: impl IntoIterator<Item = TrackId>) -> Snapshot {
        let tracks = tracks
            .into_iter()
            .filter_map(|id| self.track(id).cloned())
            .collect();
        Snapshot {
            tracks,
            links: self.links.clone(),
            scope: Scope::Named,
        }
    }

    /// La pile entière et les liens, clonés.
    pub(crate) fn snapshot_all(&self) -> Snapshot {
        Snapshot {
            tracks: self.tracks.clone(),
            links: self.links.clone(),
            scope: Scope::All,
        }
    }

    /// Remet ce que `snapshot` garde — chaque piste nommée à la place de
    /// celle qui porte son identifiant, ou la pile entière —, l'index par
    /// identifiant avec, puis les liens ; rend le même instantané de l'état
    /// juste avant, de quoi refaire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si une piste nommée n'est plus dans la
    /// timeline ; [`Error::DuplicateClip`] si deux pistes de la pile remise
    /// portent un même clip. Ni l'un ni l'autre ne se produit sur un
    /// instantané pris par l'historique, qui défait dans l'ordre inverse
    /// de ce qu'il a fait. Rien n'est écrit sur refus.
    pub(crate) fn restore(&mut self, snapshot: &Snapshot) -> Result<Snapshot, Error> {
        let before = match snapshot.scope {
            Scope::All => {
                let index = ClipIndex::of(&snapshot.tracks)?;
                let before = self.snapshot_all();
                self.tracks.clone_from(&snapshot.tracks);
                self.index = index;
                before
            }
            Scope::Named => {
                let ranks = self.ranks_of(&snapshot.tracks)?;
                let before = self.snapshot(snapshot.tracks.iter().map(Track::id));
                for (rank, track) in ranks.into_iter().zip(&snapshot.tracks) {
                    self.replace_track(rank, track);
                }
                before
            }
        };
        self.links.clone_from(&snapshot.links);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(before)
    }

    /// Le rang de chaque piste de `tracks` dans la pile, avant d'en
    /// remplacer une seule.
    fn ranks_of(&self, tracks: &[Track]) -> Result<Vec<usize>, Error> {
        tracks
            .iter()
            .map(|track| {
                self.position_of(track.id())
                    .ok_or(Error::UnknownTrack { track: track.id() })
            })
            .collect()
    }

    /// Remplace la piste de rang `rank` par `track`, qui porte le même
    /// identifiant, et réécrit dans l'index les clips de l'une puis de
    /// l'autre.
    fn replace_track(&mut self, rank: usize, track: &Track) {
        self.index.forget_track(&self.tracks[rank]);
        for (start, clip) in track.clips() {
            let placement = Placement {
                track: track.id(),
                start: *start,
            };
            self.index.insert(clip.id, placement);
        }
        self.tracks[rank].clone_from(track);
    }
}

#[cfg(test)]
mod tests {
    use crate::timeline::LinkGroup;
    use crate::timeline::tests::{placed, seconds_at, timeline};
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn a_named_snapshot_puts_back_the_track_and_its_clips_in_the_index() -> TestResult {
        let mut timeline = timeline()?;
        let (track, first) = placed(&mut timeline, 0, 2)?;
        let (other, elsewhere) = placed(&mut timeline, 0, 1)?;
        let snapshot = timeline.snapshot([track]);
        let later = seconds_at(&mut timeline, 5, 1)?;
        timeline.add_clip(track, later.clone())?;
        assert_eq!(timeline.remove_clip(first.id), Some(first.clone()));
        assert_eq!(timeline.remove_clip(elsewhere.id), Some(elsewhere));
        let after = timeline.restore(&snapshot)?;
        assert_eq!(
            timeline.remove_clip(later.id),
            None,
            "le clip posé après l'instantané est oublié de l'index"
        );
        assert_eq!(
            timeline.remove_clip(first.id),
            Some(first),
            "le premier est de retour"
        );
        assert_eq!(
            timeline.track(other).map(|track| track.clips().len()),
            Some(0),
            "l'autre piste n'est pas touchée"
        );
        timeline.restore(&after)?;
        assert_eq!(
            timeline.remove_clip(later.id),
            Some(later),
            "de quoi refaire"
        );
        timeline.check_invariants()
    }

    #[test]
    fn a_whole_snapshot_puts_back_a_removed_track_at_its_rank_with_its_links() -> TestResult {
        let mut timeline = timeline()?;
        let (video, image) = placed(&mut timeline, 0, 2)?;
        let audio = timeline.add_track(TrackKind::Audio, "A")?;
        let sound = seconds_at(&mut timeline, 0, 2)?;
        timeline.add_clip(audio, sound.clone())?;
        let (top, _) = placed(&mut timeline, 0, 1)?;
        let group = timeline.link(&[image.id, sound.id])?;
        let snapshot = timeline.snapshot_all();
        timeline.remove_track(audio);
        assert_eq!(timeline.link_groups().count(), 0, "le groupe s'est dissous");
        let after = timeline.restore(&snapshot)?;
        let ranks: Vec<TrackId> = timeline.tracks().iter().map(Track::id).collect();
        assert_eq!(ranks, [video, audio, top], "à son rang");
        assert_eq!(timeline.link_of(sound.id).map(LinkGroup::id), Some(group));
        timeline.check_invariants()?;
        timeline.restore(&after)?;
        assert_eq!(timeline.track(audio), None, "refait");
        assert_eq!(timeline.remove_clip(sound.id), None, "et l'index le sait");
        timeline.check_invariants()
    }

    #[test]
    fn restore_refuses_a_named_track_that_is_gone_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, clip) = placed(&mut timeline, 0, 2)?;
        let snapshot = timeline.snapshot([track]);
        timeline.remove_track(track);
        assert_eq!(
            timeline.restore(&snapshot),
            Err(Error::UnknownTrack { track })
        );
        assert!(timeline.tracks().is_empty());
        assert_eq!(timeline.remove_clip(clip.id), None);
        timeline.check_invariants()
    }
}
