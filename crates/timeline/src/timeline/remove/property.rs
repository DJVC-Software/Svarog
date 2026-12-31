//! Les propriétés des trois retraits, tenues sous `proptest` : après chaque
//! retrait tiré au sort, les invariants passent, la somme des durées
//! timeline de tous les clips a baissé d'exactement ce que l'intervalle
//! recouvrait — ou, sur refus, de rien —, la durée de la timeline n'a pas
//! grandi, et chaque clip qui reste est là où le retrait le met : à sa
//! place s'il commençait avant l'intervalle ou sur une piste que le
//! retrait ne touche pas, avancé de la durée de l'intervalle s'il
//! commençait à sa fin ou après et que le trou se referme, immobile sinon.
//!
//! Mille cas, chacun une timeline tirée au sort et un à quatre retraits
//! (`draws`).

use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::clip::Clip;
use crate::error::{Error, LayerError};
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::tests::seconds;
use crate::track::Track;

use self::draws::{Draw, assemble, setup};

mod draws;

/// Où chaque clip est posé, relu sur les pistes.
type Placements = BTreeMap<ClipId, (TrackId, Timecode)>;

/// Somme des durées timeline de tous les clips, et leur nombre.
fn totals(timeline: &Timeline) -> Result<(Timecode, i64), Error> {
    let mut sum = seconds(0)?;
    let mut count = 0;
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            sum = sum.checked_add(clip.timeline_range()?.duration())?;
            count += 1;
        }
    }
    Ok((sum, count))
}

/// Ce que retirer `range` de la piste ôte à la somme des durées et au
/// nombre de clips, relu par un parcours : la partie de chaque clip dans
/// `range`, un clip de moins par clip recouvert, un de plus par clip qui
/// contient `range` et se scinde.
fn removed_by(track: &Track, range: TimeRange) -> Result<(Timecode, i64), Error> {
    let mut sum = seconds(0)?;
    let mut count = 0;
    for clip in track.clips().values() {
        let whole = clip.timeline_range()?;
        let Some(common) = whole.intersection(&range)? else {
            continue;
        };
        sum = sum.checked_add(common.duration())?;
        if common == whole {
            count -= 1;
        } else if whole.start() < range.start() && range.end() < whole.end() {
            count += 1;
        }
    }
    Ok((sum, count))
}

/// Les clips posés, relus sur les pistes, jamais dans l'index.
fn placements(timeline: &Timeline) -> Placements {
    let mut seen = BTreeMap::new();
    for track in timeline.tracks() {
        for (start, clip) in track.clips() {
            seen.insert(clip.id, (track.id(), *start));
        }
    }
    seen
}

#[derive(Debug, Clone, Copy)]
enum Op {
    RippleDelete(TrackId, ClipId),
    Lift(TrackId),
    Extract,
}

/// Un retrait de `range` sur les pistes `affected`.
struct Removal {
    op: Op,
    range: TimeRange,
    affected: Vec<TrackId>,
}

/// Le retrait que `draw` fait sur la timeline telle qu'elle est ; `None`
/// s'il vise un clip sur une piste qui n'en a pas.
fn plan(timeline: &Timeline, ids: &[TrackId], draw: Draw) -> Result<Option<Removal>, Error> {
    let at =
        |ticks, seconds| TimeRange::new(Timecode::new(ticks, 48_000)?, Timecode::new(seconds, 1)?);
    let removal = match draw {
        Draw::RippleDelete { pick, clip } => {
            let track = ids[pick % ids.len()];
            let clips: Vec<&Clip> = timeline
                .track(track)
                .into_iter()
                .flat_map(|track| track.clips().values())
                .collect();
            let Some(clip) = clips.get(clip % clips.len().max(1)) else {
                return Ok(None);
            };
            Removal {
                op: Op::RippleDelete(track, clip.id),
                range: clip.timeline_range()?,
                affected: vec![track],
            }
        }
        Draw::Lift {
            pick,
            ticks,
            seconds,
        } => Removal {
            op: Op::Lift(ids[pick % ids.len()]),
            range: at(ticks, seconds)?,
            affected: vec![ids[pick % ids.len()]],
        },
        Draw::Extract { ticks, seconds } => Removal {
            op: Op::Extract,
            range: at(ticks, seconds)?,
            affected: timeline
                .tracks()
                .iter()
                .filter(|track| !track.locked)
                .map(Track::id)
                .collect(),
        },
    };
    Ok(Some(removal))
}

impl Removal {
    fn closes(&self) -> bool {
        !matches!(self.op, Op::Lift(_))
    }

    fn run(&self, timeline: &mut Timeline) -> Result<(), Error> {
        match self.op {
            Op::RippleDelete(track, clip) => timeline.ripple_delete(track, clip).map(drop),
            Op::Lift(track) => timeline.lift(track, self.range),
            Op::Extract => timeline.extract(self.range),
        }
    }

    /// Ce que le retrait ôte à la somme des durées et au nombre de clips.
    fn expected(&self, timeline: &Timeline) -> Result<(Timecode, i64), Error> {
        let mut sum = seconds(0)?;
        let mut count = 0;
        for track in timeline.tracks() {
            if self.affected.contains(&track.id()) {
                let (removed, delta) = removed_by(track, self.range)?;
                sum = sum.checked_add(removed)?;
                count += delta;
            }
        }
        Ok((sum, count))
    }

    /// Où chaque clip de `before` doit être après le retrait, et où un clip
    /// neuf — le reste d'après d'un clip scindé — commence.
    fn check_moved(&self, before: &Placements, after: &Placements) -> Result<(), TestCaseError> {
        let (start, end) = (self.range.start(), self.range.end());
        let landing = if self.closes() { start } else { end };
        for (id, &(track, was)) in before {
            let touched = self.affected.contains(&track);
            let Some(&(now_track, now)) = after.get(id) else {
                prop_assert!(
                    touched && self.range.contains(was),
                    "{id:?} parti de {was:?}"
                );
                continue;
            };
            prop_assert_eq!(now_track, track);
            let expected = if !touched || was < start {
                was
            } else if was < end {
                landing
            } else if self.closes() {
                was.checked_sub(self.range.duration())?
            } else {
                was
            };
            prop_assert_eq!(now, expected, "{:?} posé en {:?}", id, was);
        }
        for (id, &(track, now)) in after {
            if !before.contains_key(id) {
                prop_assert!(self.affected.contains(&track), "{id:?} neuf ailleurs");
                prop_assert_eq!(now, landing, "{:?} neuf", id);
            }
        }
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn removals_keep_the_invariants_and_take_exactly_what_they_cover(setup in setup()) {
        let (mut timeline, ids) = assemble(&setup)?;
        for draw in setup.draws {
            let Some(removal) = plan(&timeline, &ids, draw)? else {
                continue;
            };
            let (sum, count) = totals(&timeline)?;
            let before = placements(&timeline);
            let duration = timeline.duration();
            let (removed, delta) = removal.expected(&timeline)?;
            match removal.run(&mut timeline) {
                Ok(()) => {
                    prop_assert_eq!(totals(&timeline)?, (sum.checked_sub(removed)?, count + delta));
                    removal.check_moved(&before, &placements(&timeline))?;
                    prop_assert!(timeline.duration() <= duration);
                }
                Err(Error::TrackLocked { track }) => {
                    prop_assert!(setup.lock_first && track == ids[0]);
                    prop_assert_eq!(placements(&timeline), before, "rien d'écrit sur refus");
                }
                Err(
                    Error::Layer(LayerError::LayerOverlap { .. })
                    | Error::TransitionTooLong { .. },
                ) => {
                    prop_assert_eq!(totals(&timeline)?, (sum, count), "rien d'écrit sur refus");
                    prop_assert_eq!(placements(&timeline), before);
                }
                Err(other) => return Err(TestCaseError::fail(other.to_string())),
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
        }
    }
}
