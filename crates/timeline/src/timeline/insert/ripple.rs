//! Quelles pistes reculent à l'insertion : la piste visée, et avec
//! `ripple_all_tracks` toutes les autres sauf les verrouillées.
//!
//! Le verrou d'une autre piste ne refuse pas l'insertion, il la tient hors
//! du recul : c'est l'usage du verrou en montage, garder un lit musical ou
//! une piste de référence immobile pendant que le reste bouge. Les
//! marqueurs et les régions ne reculent jamais, quelle que soit l'option :
//! ils annotent des instants de la timeline, pas des clips.

use crate::timeline::Timeline;

impl Timeline {
    /// Rangs des pistes qui reculent : la piste de rang `rank`, et avec
    /// `all` toutes les autres sauf les verrouillées, dans l'ordre
    /// d'empilement.
    pub(super) fn rippled(&self, rank: usize, all: bool) -> Vec<usize> {
        if !all {
            return vec![rank];
        }
        (0..self.tracks.len())
            .filter(|&other| other == rank || !self.tracks[other].locked)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::marker::{Marker, MarkerColor};
    use crate::range::TimeRange;
    use crate::region::{Region, RegionKind};
    use crate::timecode::Timecode;
    use crate::timeline::insert::tests::{insertion, span, spans, track_mut, track_of};
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::track::TrackKind;
    use crate::track::tests::layer_at;
    use crate::transition::{Transition, TransitionKind};

    type TestResult = Result<(), Error>;

    #[test]
    fn rippled_is_the_target_alone_or_every_unlocked_track_in_stacking_order() -> TestResult {
        let mut timeline = timeline()?;
        for _ in 0..3 {
            timeline.add_track(TrackKind::Audio, "A")?;
        }
        let middle = timeline.tracks()[1].id();
        track_mut(&mut timeline, middle)?.locked = true;
        assert_eq!(timeline.rippled(2, false), [2]);
        assert_eq!(timeline.rippled(2, true), [0, 2], "la verrouillée reste");
        assert_eq!(
            timeline.rippled(1, true),
            [0, 1, 2],
            "la piste visée est toujours du nombre : c'est l'insertion qui la refuse"
        );
        Ok(())
    }

    #[test]
    fn insert_with_ripple_all_tracks_moves_the_other_tracks_but_not_the_locked_ones() -> TestResult
    {
        let mut timeline = timeline()?;
        let (video, _) = placed(&mut timeline, 0, 4)?;
        let (other, _) = placed(&mut timeline, 1, 2)?;
        let (locked, _) = placed(&mut timeline, 0, 4)?;
        track_mut(&mut timeline, locked)?.locked = true;
        let text = timeline.add_track(TrackKind::Text, "T")?;
        for (at, seconds) in [(0, 2), (2, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, text)?.add_layer(layer)?;
        }
        let inserted = seconds_at(&mut timeline, 0, 2)?;
        timeline.insert(inserted, insertion(video, seconds(2)?, true))?;
        assert_eq!(
            spans(&timeline, video)?,
            [span(0, 2)?, span(2, 4)?, span(4, 6)?]
        );
        assert_eq!(
            spans(&timeline, other)?,
            [span(1, 2)?, span(4, 5)?],
            "scindé et reculé"
        );
        assert_eq!(spans(&timeline, locked)?, [span(0, 4)?], "le verrou tient");
        let layers: Vec<TimeRange> = track_of(&timeline, text)?
            .layers()
            .map(|layer| layer.range)
            .collect();
        assert_eq!(
            layers,
            [span(0, 2)?, span(4, 5)?],
            "le calque traversé reste, celui qui suit recule"
        );
        timeline.check_invariants()
    }

    #[test]
    fn insert_without_ripple_leaves_the_other_tracks_in_place() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = placed(&mut timeline, 0, 4)?;
        let (other, _) = placed(&mut timeline, 1, 2)?;
        let inserted = seconds_at(&mut timeline, 0, 2)?;
        timeline.insert(inserted, insertion(video, seconds(2)?, false))?;
        assert_eq!(
            spans(&timeline, video)?,
            [span(0, 2)?, span(2, 4)?, span(4, 6)?]
        );
        assert_eq!(spans(&timeline, other)?, [span(1, 3)?]);
        timeline.check_invariants()
    }

    #[test]
    fn insert_never_moves_the_markers_nor_the_regions() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = placed(&mut timeline, 0, 4)?;
        let marker = Marker {
            id: timeline.fresh()?,
            at: seconds(3)?,
            label: "Vérifier".to_owned(),
            color: MarkerColor::Red,
            note: None,
        };
        timeline.markers_mut().insert(marker.clone())?;
        let region = Region {
            id: timeline.fresh()?,
            range: span(2, 5)?,
            label: "Chapitre".to_owned(),
            kind: RegionKind::Chapter,
        };
        timeline.regions_mut().insert(region.clone())?;
        let inserted = seconds_at(&mut timeline, 0, 2)?;
        timeline.insert(inserted, insertion(video, seconds(2)?, true))?;
        assert_eq!(timeline.duration(), seconds(6)?, "les clips ont reculé");
        assert_eq!(timeline.markers().iter().collect::<Vec<_>>(), [&marker]);
        assert_eq!(timeline.regions().iter().collect::<Vec<_>>(), [&region]);
        timeline.check_invariants()
    }

    // La piste visée, écrite en premier, a un clip que `at` traverse : sans
    // le jugement préalable, elle serait scindée et reculée avant le refus.
    #[test]
    fn a_split_refused_on_any_rippled_track_writes_nothing_anywhere() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = placed(&mut timeline, 0, 4)?;
        let (other, _) = placed(&mut timeline, 0, 2)?;
        let second = seconds_at(&mut timeline, 2, 2)?;
        timeline.add_clip(other, second)?;
        let cross = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(3, 2)?,
        };
        track_mut(&mut timeline, other)?.set_transition(seconds(2)?, cross)?;
        let inserted = seconds_at(&mut timeline, 0, 1)?;
        assert_eq!(
            timeline.insert(inserted.clone(), insertion(video, seconds(3)?, true)),
            Err(Error::TransitionTooLong {
                at: seconds(2)?,
                max: seconds(1)?,
            }),
            "la scission de l'autre piste laisserait le fondu plus long que sa moitié"
        );
        assert_eq!(
            spans(&timeline, video)?,
            [span(0, 4)?],
            "la piste visée, jugée avant, n'est ni scindée ni reculée"
        );
        assert_eq!(spans(&timeline, other)?, [span(0, 2)?, span(2, 4)?]);
        assert_eq!(timeline.remove_clip(inserted.id), None);
        timeline.insert(inserted, insertion(video, seconds(3)?, false))?;
        assert_eq!(
            spans(&timeline, video)?,
            [span(0, 3)?, span(3, 4)?, span(4, 5)?],
            "sans ripple, rien ne gêne"
        );
        timeline.check_invariants()
    }
}
