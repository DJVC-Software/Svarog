//! Les tests de la scission d'un clip seul ; ceux d'un clip lié sont
//! dans `links/tests`.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::ratio::Ratio;
use crate::timeline::property::draws::speed;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{placed, seconds_at, timeline};
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};

use super::*;

type TestResult = Result<(), Error>;

/// Un clip par `(écart avant lui, secondes de source, vitesse)`.
type Spans = Vec<(i64, i64, (i64, u32))>;

fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
    timeline.track(id).ok_or(Error::UnknownTrack { track: id })
}

fn fade(kind: TransitionKind, num: i64, den: u32) -> Result<Transition, Error> {
    Ok(Transition {
        kind,
        duration: Timecode::new(num, den)?,
    })
}

/// Scinde `whole` en `at` et relit les deux moitiés sur la piste : ce
/// que [`Clip::split_at`] donne, la droite sous un identifiant neuf.
fn split_and_read(
    timeline: &mut Timeline,
    whole: (TrackId, Clip),
    at: Timecode,
) -> Result<(Clip, Clip), Error> {
    let (track, whole) = whole;
    let ids = timeline.split(track, at)?;
    let placed = track_of(timeline, track)?;
    let no_clip = |at| Error::NoClipAt { track, at };
    let left = placed
        .clip_at(whole.position)
        .ok_or(no_clip(whole.position))?
        .clone();
    let right = placed.clip_at(at).ok_or(no_clip(at))?.clone();
    assert_eq!(ids, (left.id, right.id));
    assert_eq!(left.id, whole.id, "la gauche garde l'identifiant");
    assert_ne!(right.id, whole.id, "la droite en reçoit un neuf");
    let mut unnamed = right.clone();
    unnamed.id = whole.id;
    assert_eq!(whole.split_at(at)?, Some((left.clone(), unnamed)));
    timeline.check_invariants()?;
    Ok((left, right))
}

#[test]
fn split_writes_both_halves_on_the_track_and_in_the_index() -> TestResult {
    let mut timeline = timeline()?;
    let whole = placed(&mut timeline, 1, 4)?;
    let (left, right) = split_and_read(&mut timeline, whole, Timecode::new(12, 5)?)?;
    assert_eq!(left.source.end(), Timecode::new(7, 5)?);
    assert_eq!(right.position, Timecode::new(12, 5)?);
    assert_eq!(timeline.duration(), Timecode::new(5, 1)?, "rien ne bouge");
    assert_eq!(timeline.remove_clip(right.id), Some(right), "l'index suit");
    assert_eq!(timeline.remove_clip(left.id), Some(left));
    timeline.check_invariants()
}

#[test]
fn split_on_a_boundary_or_where_no_clip_plays_is_refused_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, first) = placed(&mut timeline, 0, 2)?;
    let second = seconds_at(&mut timeline, 3, 1)?;
    timeline.add_clip(track, second.clone())?;
    let at = |num| Timecode::new(num, 1);
    let refused = timeline.split(track, at(2)?);
    assert_eq!(
        refused,
        Err(Error::AtBoundary {
            clip: first.id,
            at: at(2)?
        })
    );
    // 12/5 s, la soixantième trame, dans le trou `[2, 3)`.
    let gap = Timecode::new(12, 5)?;
    let refused = timeline.split(track, gap);
    assert_eq!(refused, Err(Error::NoClipAt { track, at: gap }));
    let unknown: TrackId = timeline.fresh()?;
    let refused = timeline.split(unknown, at(1)?);
    assert_eq!(refused, Err(Error::UnknownTrack { track: unknown }));
    let kept: Vec<Clip> = track_of(&timeline, track)?
        .clips()
        .values()
        .cloned()
        .collect();
    assert_eq!(kept, [first, second], "rien n'est écrit sur refus");
    timeline.check_invariants()
}

#[test]
fn split_keeps_the_transitions_on_the_original_cuts_and_none_on_the_new_one() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _) = placed(&mut timeline, 0, 2)?;
    let middle = seconds_at(&mut timeline, 2, 2)?;
    let last = seconds_at(&mut timeline, 4, 2)?;
    timeline.add_clip(track, middle.clone())?;
    timeline.add_clip(track, last)?;
    let cross = fade(TransitionKind::CrossFade, 1, 2)?;
    let dip = fade(TransitionKind::DipToBlack, 1, 4)?;
    let cut = |num| Timecode::new(num, 1);
    let placed = timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?;
    placed.set_transition(cut(2)?, cross.clone())?;
    placed.set_transition(cut(4)?, dip.clone())?;
    split_and_read(&mut timeline, (track, middle), cut(3)?)?;
    let placed = track_of(&timeline, track)?;
    assert_eq!(placed.transition_at(cut(2)?), Some(&cross), "à son début");
    assert_eq!(placed.transition_at(cut(4)?), Some(&dip), "à sa fin");
    assert_eq!(placed.transition_at(cut(3)?), None, "la coupe nouvelle");
    Ok(())
}

#[test]
fn split_that_would_leave_a_transition_longer_than_its_half_is_refused() -> TestResult {
    let mut timeline = timeline()?;
    let (track, first) = placed(&mut timeline, 0, 2)?;
    let second = seconds_at(&mut timeline, 2, 2)?;
    timeline.add_clip(track, second)?;
    let cut = Timecode::new(2, 1)?;
    let cross = fade(TransitionKind::CrossFade, 8, 5)?;
    timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?
        .set_transition(cut, cross.clone())?;
    let too_long = Err(Error::TransitionTooLong {
        at: cut,
        max: Timecode::new(1, 1)?,
    });
    let refused = timeline.split(track, Timecode::new(3, 1)?);
    assert_eq!(refused, too_long, "l'entrant scindé");
    let refused = timeline.split(track, Timecode::new(1, 1)?);
    assert_eq!(refused, too_long, "le sortant scindé");
    let placed = track_of(&timeline, track)?;
    assert_eq!(placed.clips().len(), 2, "rien n'est écrit sur refus");
    assert_eq!(placed.transition_at(cut), Some(&cross));
    // À la limite, le fondu tient : la moitié droite dure exactement 8/5.
    split_and_read(&mut timeline, (track, first), Timecode::new(2, 5)?)?;
    assert_eq!(track_of(&timeline, track)?.transition_at(cut), Some(&cross));
    Ok(())
}

/// Somme des durées sur la piste et des durées de source de ses clips.
fn totals(timeline: &Timeline, track: TrackId) -> Result<(Timecode, Timecode), Error> {
    let zero = Timecode::new(0, 1)?;
    let mut sums = (zero, zero);
    for clip in track_of(timeline, track)?.clips().values() {
        sums.0 = sums.0.checked_add(clip.timeline_range()?.duration())?;
        sums.1 = sums.1.checked_add(clip.source.duration())?;
    }
    Ok(sums)
}

/// Une piste de clips de 1 à 3 s de source, espacés de 0 à 2 s, à des
/// vitesses dont une fractionnaire, et des instants de coupe au tick de
/// 48 kHz dans son étendue. Tout tient dans une base sous `u32` : aucun
/// débordement possible, donc chaque échec est une faute de logique.
fn spans_and_cuts() -> impl Strategy<Value = (Spans, Vec<i64>)> {
    (
        prop::collection::vec((0..=2i64, 1..=3i64, speed()), 1..8),
        prop::collection::vec((0..40 * 25i64).prop_map(frame_ticks), 1..24),
    )
}

proptest! {
    #[test]
    fn split_keeps_the_invariants_and_the_total_durations(
        (spans, cuts) in spans_and_cuts()
    ) {
        let mut timeline = timeline()?;
        let track = timeline.add_track(TrackKind::Video, "V")?;
        let mut position = Timecode::new(0, 1)?;
        for (gap, seconds, (num, den)) in spans {
            let mut clip = seconds_at(&mut timeline, 0, seconds)?;
            clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
            clip.speed = Ratio::new(num, den)?;
            timeline.add_clip(track, clip.clone())?;
            position = clip.timeline_range()?.end();
        }
        let before = totals(&timeline, track)?;
        let mut count = track_of(&timeline, track)?.clips().len();
        for ticks in cuts {
            match timeline.split(track, Timecode::new(ticks, 48_000)?) {
                Ok((left, right)) => {
                    prop_assert_ne!(left, right);
                    count += 1;
                }
                Err(Error::NoClipAt { .. } | Error::AtBoundary { .. }) => {}
                Err(other) => return Err(TestCaseError::fail(other.to_string())),
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
            prop_assert_eq!(totals(&timeline, track)?, before);
            prop_assert_eq!(track_of(&timeline, track)?.clips().len(), count);
        }
    }
}
