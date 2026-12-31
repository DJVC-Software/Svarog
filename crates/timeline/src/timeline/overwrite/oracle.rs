//! L'oracle de l'écrasement, sous `proptest` : ce qui joue à chaque instant
//! d'intérêt — le média, l'instant de sa source, la vitesse — relu par un
//! parcours des clips, jamais par un index, avant et après. Hors de
//! l'intervalle écrasé, c'est la même trame de la même source ; dedans, le
//! clip posé ; et deux clips consécutifs ne partagent aucun instant.

use std::cmp::max;

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{MediaId, TrackId};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::overwrite::tests::track_of;
use crate::timeline::property::draws::speed;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds_at, timeline};
use crate::track::{Track, TrackKind};

/// Un clip par `(écart avant lui, secondes de source, vitesse)`, ou un
/// écrasement par `(tick de 48 kHz, secondes de source, vitesse)`.
type Spans = Vec<(i64, i64, (i64, u32))>;

/// Ce qui joue à un instant : le média, l'instant de sa source, la vitesse.
type Played = Option<(MediaId, Timecode, Ratio)>;

/// Une piste de clips de 1 à 3 s de source, espacés de 0 à 2 s, à des
/// vitesses dont une fractionnaire, puis des écrasements au tick de 48 kHz
/// dans son étendue, aux mêmes vitesses. Chaque vitesse garde ses sources
/// sur une grille dont la base tient sous `u32` : aucun débordement
/// possible, donc chaque échec est une faute de logique.
fn spans_and_writes() -> impl Strategy<Value = (Spans, Spans)> {
    (
        prop::collection::vec((0..=2i64, 1..=3i64, speed()), 1..8),
        prop::collection::vec(
            ((0..40 * 25i64).prop_map(frame_ticks), 1..=3i64, speed()),
            1..12,
        ),
    )
}

/// Une piste vidéo pavée de `spans`, sans transition.
fn tiled(timeline: &mut Timeline, spans: &Spans) -> Result<TrackId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut position = Timecode::new(0, 1)?;
    for &(gap, seconds, (num, den)) in spans {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        clip.speed = Ratio::new(num, den)?;
        timeline.add_clip(track, clip.clone())?;
        position = clip.timeline_range()?.end();
    }
    Ok(track)
}

/// Ce que `clip` joue en `at`, s'il y joue.
fn played_by(clip: &Clip, at: Timecode) -> Result<Played, Error> {
    if !clip.timeline_range()?.contains(at) {
        return Ok(None);
    }
    let offset = at
        .checked_sub(clip.position)?
        .checked_mul_ratio(clip.speed)?;
    let instant = clip.source.start().checked_add(offset)?;
    Ok(Some((clip.media, instant, clip.speed)))
}

/// Ce qui joue en `at` sur la piste, relu par un parcours.
fn played(track: &Track, at: Timecode) -> Result<Played, Error> {
    for clip in track.clips().values() {
        if let Some(playing) = played_by(clip, at)? {
            return Ok(Some(playing));
        }
    }
    Ok(None)
}

/// Ce qui joue à chaque borne de clip et de `covered`, un tick avant, sur
/// elle et un tick après.
fn snapshot(track: &Track, covered: TimeRange) -> Result<Vec<(Timecode, Played)>, Error> {
    let tick = Timecode::new(1, 48_000)?;
    let mut bounds = vec![covered.start(), covered.end()];
    for clip in track.clips().values() {
        let range = clip.timeline_range()?;
        bounds.extend([range.start(), range.end()]);
    }
    let mut seen = Vec::with_capacity(bounds.len() * 3);
    for at in bounds {
        for sample in [at.checked_sub(tick)?, at, at.checked_add(tick)?] {
            seen.push((sample, played(track, sample)?));
        }
    }
    Ok(seen)
}

/// Hors de l'intervalle du clip posé, la même trame de la même source
/// joue ; dedans, le clip posé ; et deux clips consécutifs ne partagent
/// aucun instant.
fn check_written(
    track: &Track,
    placed: &Clip,
    was: &[(Timecode, Played)],
) -> Result<(), TestCaseError> {
    for &(at, before) in was {
        // Sous le clip posé, c'est lui qui joue ; ailleurs, ce qui jouait.
        let expected = played_by(placed, at)?.map_or(before, Some);
        prop_assert_eq!(played(track, at)?, expected, "{:?}", at);
    }
    let mut end: Option<Timecode> = None;
    for clip in track.clips().values() {
        let range = clip.timeline_range()?;
        prop_assert!(end.is_none_or(|end| end <= range.start()), "{:?}", range);
        end = Some(range.end());
    }
    Ok(())
}

proptest! {
    #[test]
    fn overwrite_keeps_the_invariants_and_changes_nothing_outside_what_it_covers(
        (spans, writes) in spans_and_writes()
    ) {
        let mut timeline = timeline()?;
        let track = tiled(&mut timeline, &spans)?;
        for (ticks, seconds, (num, den)) in writes {
            // Le clip reçu est posé à zéro : c'est `at` qui le place.
            let mut clip = seconds_at(&mut timeline, 0, seconds)?;
            clip.speed = Ratio::new(num, den)?;
            let at = Timecode::new(ticks, 48_000)?;
            let placed = Clip { position: at, ..clip.clone() };
            let covered = placed.timeline_range()?;
            let was = snapshot(track_of(&timeline, track)?, covered)?;
            let duration = timeline.duration();
            let id = timeline.overwrite(track, at, clip.clone())?;
            prop_assert_eq!(id, clip.id);
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
            check_written(track_of(&timeline, track)?, &placed, &was)?;
            prop_assert_eq!(timeline.duration(), max(duration, covered.end()));
        }
    }
}
