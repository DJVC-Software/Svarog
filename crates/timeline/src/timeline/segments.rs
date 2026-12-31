//! Le découpage du rendu : des segments contigus sur chacun desquels
//! l'ensemble des clips actifs ne change pas.
//!
//! Le rendu travaille par segments (docs/INGENIERIE.md § 4.3, levier 4) :
//! un segment se compile en un seul graphe de filtres, et un segment sans
//! clip est du noir à produire. Seuls les clips actifs comptent ici ; ce qui
//! occupe la place, actif ou non, se lit par [`Timeline::clips_at`] et
//! [`Timeline::gaps`].

use std::collections::BTreeSet;

use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::stored_range;

/// Un intervalle de la timeline sur lequel l'ensemble des clips actifs ne
/// change pas.
///
/// Deux segments consécutifs diffèrent par au moins un clip : un segment est
/// aussi long qu'il peut l'être. Vide de clips, c'est un trou toutes pistes
/// confondues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Instants couverts.
    pub range: TimeRange,
    /// Clips actifs sur tout l'intervalle, un par piste au plus, dans
    /// l'ordre d'empilement des pistes : le premier est au fond.
    pub clips: Vec<(TrackId, ClipId)>,
}

impl Timeline {
    /// Découpe `[0, duration)` en segments contigus, du premier au dernier
    /// instant, sur chacun desquels l'ensemble des clips actifs ne change
    /// pas ; vide si la timeline l'est.
    ///
    /// Les bornes sont zéro, la durée, et le début et la fin de chaque clip
    /// actif entre les deux ; ce qui est posé avant zéro est coupé à zéro,
    /// comme pour [`Timeline::duration`]. Un clip désactivé n'y figure pas,
    /// mais sa place reste couverte : un segment sans clip est un trou.
    /// O(s · p · log n) pour `s` segments et `p` pistes.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la durée d'un segment sort de l'étendue de
    /// [`Timecode`] : deux bornes dans des bases premières entre elles
    /// peuvent donner un dénominateur qui dépasse `u32`.
    pub fn segments(&self) -> Result<Vec<Segment>, Error> {
        let bounds = self.bounds();
        bounds
            .iter()
            .zip(bounds.iter().skip(1))
            .map(|(&start, &end)| {
                let range = TimeRange::between(start, end)?;
                // Le début et la fin de chaque clip actif sont des bornes :
                // un clip actif sur un instant du segment l'est sur tout le
                // segment, et donc à son début.
                let clips = self
                    .clips_at(start)
                    .filter(|(_, clip)| clip.enabled)
                    .map(|(track, clip)| (track.id(), clip.id))
                    .collect();
                Ok(Segment { range, clips })
            })
            .collect()
    }

    /// Les bornes des segments, triées et dédoublonnées : zéro, la durée si
    /// elle n'est pas nulle, et entre les deux le début et la fin de chaque
    /// clip actif.
    fn bounds(&self) -> BTreeSet<Timecode> {
        let duration = self.duration();
        let mut bounds = BTreeSet::from([Timecode::ZERO, duration]);
        let active = self
            .tracks
            .iter()
            .flat_map(|track| track.clips().values())
            .filter(|clip| clip.enabled)
            .map(stored_range);
        for range in active {
            bounds.extend(
                [range.start(), range.end()]
                    .into_iter()
                    .filter(|&at| Timecode::ZERO < at && at < duration),
            );
        }
        bounds
    }
}

// `clip_over` est `pub(crate)` : les trous se testent avec les mêmes bornes
// fractionnaires.
#[cfg(test)]
pub(crate) mod tests {
    use proptest::prelude::*;

    use crate::clip::Clip;
    use crate::error::Operation;
    use crate::timeline::tests::{placed, seconds_at, timeline};
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    /// `[start, end)` en secondes entières.
    fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(Timecode::new(start, 1)?, Timecode::new(end, 1)?)
    }

    fn segment(start: i64, end: i64, clips: &[(TrackId, ClipId)]) -> Result<Segment, Error> {
        Ok(Segment {
            range: span(start, end)?,
            clips: clips.to_vec(),
        })
    }

    /// Clip actif qui occupe exactement `range`, source depuis zéro.
    pub(crate) fn clip_over(timeline: &mut Timeline, range: TimeRange) -> Result<Clip, Error> {
        let clip = seconds_at(timeline, 0, 1)?;
        Ok(Clip {
            source: TimeRange::new(Timecode::new(0, 1)?, range.duration())?,
            position: range.start(),
            ..clip
        })
    }

    #[test]
    fn segments_of_two_overlapping_clips_on_two_tracks_are_three() -> TestResult {
        let mut timeline = timeline()?;
        let (bottom, first) = placed(&mut timeline, 0, 2)?;
        let (top, second) = placed(&mut timeline, 1, 2)?;
        let alone = (bottom, first.id);
        let above = (top, second.id);
        assert_eq!(
            timeline.segments()?,
            [
                segment(0, 1, &[alone])?,
                segment(1, 2, &[alone, above])?,
                segment(2, 3, &[above])?,
            ]
        );
        Ok(())
    }

    #[test]
    fn segments_of_an_empty_timeline_are_none() -> TestResult {
        let mut timeline = timeline()?;
        assert_eq!(timeline.segments()?, []);
        timeline.add_track(TrackKind::Video, "V1")?;
        assert_eq!(timeline.segments()?, [], "une piste vide n'y change rien");
        Ok(())
    }

    #[test]
    fn segments_leave_out_disabled_clips_but_cover_their_place() -> TestResult {
        let mut timeline = timeline()?;
        let (bottom, first) = placed(&mut timeline, 0, 2)?;
        let top = timeline.add_track(TrackKind::Video, "V2")?;
        let mut disabled = seconds_at(&mut timeline, 1, 2)?;
        disabled.enabled = false;
        timeline.add_clip(top, disabled)?;
        assert_eq!(
            timeline.segments()?,
            [segment(0, 2, &[(bottom, first.id)])?, segment(2, 3, &[])?],
            "ni borne en 1, ni clip : mais [2, 3) reste à rendre"
        );
        Ok(())
    }

    #[test]
    fn segments_start_at_zero_and_cover_the_gaps_between_clips() -> TestResult {
        let mut timeline = timeline()?;
        let (track, first) = placed(&mut timeline, 1, 1)?;
        let second = seconds_at(&mut timeline, 3, 1)?;
        timeline.add_clip(track, second.clone())?;
        assert_eq!(
            timeline.segments()?,
            [
                segment(0, 1, &[])?,
                segment(1, 2, &[(track, first.id)])?,
                segment(2, 3, &[])?,
                segment(3, 4, &[(track, second.id)])?,
            ]
        );
        let adjacent = seconds_at(&mut timeline, 2, 1)?;
        timeline.add_clip(track, adjacent.clone())?;
        assert_eq!(
            timeline.segments()?[2],
            segment(2, 3, &[(track, adjacent.id)])?,
            "une coupe entre deux clips adjacents est une borne"
        );
        Ok(())
    }

    #[test]
    fn segments_cut_at_zero_what_lies_before() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, -2, 1)?;
        assert_eq!(timeline.segments()?, [], "tout avant zéro : rien à rendre");
        let straddling = seconds_at(&mut timeline, -1, 2)?;
        timeline.add_clip(track, straddling.clone())?;
        let kept = segment(0, 1, &[(track, straddling.id)])?;
        assert_eq!(timeline.segments()?, [kept]);
        Ok(())
    }

    #[test]
    fn segments_report_an_overflow_between_two_incommensurable_bounds() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : la durée du segment
        // [1/65537, 1/65536) a un dénominateur qui dépasse u32.
        let mut timeline = timeline()?;
        let fine = Timecode::new(1, 65_536)?;
        let coarse = Timecode::new(1, 65_537)?;
        let bottom = timeline.add_track(TrackKind::Video, "V1")?;
        let short = clip_over(&mut timeline, TimeRange::new(Timecode::new(0, 1)?, fine)?)?;
        // Les deux bornes sont hors trame par construction — c'est le
        // sujet du test —, et `add_clip` les refuserait (SV-266) :
        // elles s'écrivent par la pose interne, comme un fichier relu
        // sans ses règles.
        timeline.place(bottom, short)?;
        let top = timeline.add_track(TrackKind::Video, "V2")?;
        let long = clip_over(&mut timeline, TimeRange::new(coarse, Timecode::new(1, 1)?)?)?;
        timeline.place(top, long)?;
        let operation = Operation::Sub(fine, coarse);
        assert_eq!(timeline.segments(), Err(Error::Overflow { operation }));
        Ok(())
    }

    /// Piste par rang, secondes entières dans une plage étroite : les clips
    /// se touchent, se chevauchent d'une piste à l'autre et sont souvent
    /// refusés sur la même.
    fn any_clip() -> impl Strategy<Value = (usize, i64, i64, bool)> {
        (0..3usize, 0..10i64, 1..=3i64, any::<bool>())
    }

    /// Trois pistes vidéo et ceux des clips de `specs` qui n'y chevauchent rien.
    fn build(specs: &[(usize, i64, i64, bool)]) -> Result<Timeline, Error> {
        let mut timeline = timeline()?;
        let mut tracks = Vec::with_capacity(3);
        for name in ["V1", "V2", "V3"] {
            tracks.push(timeline.add_track(TrackKind::Video, name)?);
        }
        for &(pick, at, seconds, enabled) in specs {
            let mut clip = seconds_at(&mut timeline, at, seconds)?;
            clip.enabled = enabled;
            match timeline.add_clip(tracks[pick], clip) {
                Ok(()) | Err(Error::Overlap { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(timeline)
    }

    /// Les clips actifs sous `at`, relus par un parcours des pistes, jamais
    /// par leur index.
    fn active_at(timeline: &Timeline, at: Timecode) -> Result<Vec<(TrackId, ClipId)>, Error> {
        let mut seen = Vec::new();
        for track in timeline.tracks() {
            for clip in track.clips().values() {
                if clip.enabled && clip.timeline_range()?.contains(at) {
                    seen.push((track.id(), clip.id));
                }
            }
        }
        Ok(seen)
    }

    proptest! {
        #[test]
        fn segments_tile_the_timeline_from_zero_to_its_duration(
            specs in prop::collection::vec(any_clip(), 0..32)
        ) {
            let timeline = build(&specs)?;
            let segments = timeline.segments()?;
            let mut cursor = Timecode::new(0, 1)?;
            for segment in &segments {
                prop_assert_eq!(segment.range.start(), cursor, "contigus depuis zéro");
                cursor = segment.range.end();
            }
            prop_assert_eq!(cursor, timeline.duration(), "jusqu'à la durée");
            for pair in segments.windows(2) {
                prop_assert_ne!(&pair[0].clips, &pair[1].clips, "aussi longs que possible");
            }
            // Bornes entières : chaque demi-seconde de [0, durée) tombe dans
            // un segment, qui porte exactement les clips actifs à cet instant.
            let half = Timecode::new(1, 2)?;
            let mut at = Timecode::new(0, 1)?;
            while at < timeline.duration() {
                let holder = segments.iter().find(|segment| segment.range.contains(at));
                let expected = active_at(&timeline, at)?;
                prop_assert_eq!(holder.map(|segment| segment.clips.clone()), Some(expected));
                at = at.checked_add(half)?;
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
        }
    }
}
