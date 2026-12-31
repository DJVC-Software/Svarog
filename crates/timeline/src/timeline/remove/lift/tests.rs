//! Le retrait d'un intervalle d'une piste : le trou reste, les restes aux
//! bornes, les transitions qui survivent, les calques en place, les refus.

use crate::timeline::remove::tests::{
    fade, layer_spans, span, spans, three_faded, track_mut, track_of,
};
use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
use crate::track::TrackKind;
use crate::track::tests::layer_at;

use super::*;

type TestResult = Result<(), Error>;

#[test]
fn lift_keeps_the_duration_of_the_timeline_and_leaves_the_hole() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, second, third]) = three_faded(&mut timeline)?;
    timeline.lift(track, span(1, 5)?)?;
    assert_eq!(
        timeline.duration(),
        seconds(6)?,
        "[5, 6) finit toujours en 6"
    );
    assert_eq!(spans(&timeline, track)?, [span(0, 1)?, span(5, 6)?]);
    assert_eq!(timeline.gaps(track)?, [span(1, 5)?], "le trou reste");
    let read = track_of(&timeline, track)?;
    let before = read.clip_at(seconds(0)?).cloned();
    assert_eq!(
        before.map(|clip| (clip.id, clip.source)),
        Some((first.id, span(0, 1)?)),
        "rogné par la fin, la source avec"
    );
    let after = read.clip_at(seconds(5)?).cloned();
    assert_eq!(
        after.clone().map(|clip| (clip.id, clip.source)),
        Some((third.id, span(1, 2)?)),
        "rogné par le début, sans bouger"
    );
    assert_eq!(timeline.remove_clip(second.id), None, "recouvert, oublié");
    assert_eq!(timeline.remove_clip(third.id), after, "l'index suit");
    timeline.check_invariants()
}

#[test]
fn lift_inside_a_clip_splits_it_and_names_the_part_after() -> TestResult {
    let mut timeline = timeline()?;
    let (track, whole) = placed(&mut timeline, 0, 6)?;
    timeline.lift(track, span(2, 4)?)?;
    assert_eq!(spans(&timeline, track)?, [span(0, 2)?, span(4, 6)?]);
    let clips: Vec<Clip> = track_of(&timeline, track)?
        .clips()
        .values()
        .cloned()
        .collect();
    assert_eq!(clips[0].id, whole.id);
    assert_ne!(clips[1].id, whole.id, "le reste d'après est neuf");
    assert_eq!(clips[1].source, span(4, 6)?);
    assert_eq!(timeline.duration(), seconds(6)?);
    assert_eq!(
        timeline.remove_clip(clips[1].id),
        Some(clips[1].clone()),
        "indexé"
    );
    timeline.check_invariants()
}

#[test]
fn lift_drops_the_transitions_of_the_cuts_that_disappear_and_keeps_the_others() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _) = three_faded(&mut timeline)?;
    timeline.lift(track, span(3, 5)?)?;
    let read = track_of(&timeline, track)?;
    assert_eq!(
        read.transition_at(seconds(2)?),
        Some(&fade(1, 2)?),
        "[2, 3) garde sa coupe et tient encore le fondu"
    );
    assert_eq!(
        read.transition_at(seconds(4)?),
        None,
        "la coupe en 4 a disparu"
    );
    // 11/5 s : la cinquante-cinquième trame, un cinquième après la coupe.
    let fifth = Timecode::new(1, 5)?;
    let refused = timeline.lift(
        track,
        TimeRange::between(Timecode::new(11, 5)?, seconds(3)?)?,
    );
    assert_eq!(
        refused,
        Err(Error::TransitionTooLong {
            at: seconds(2)?,
            max: fifth,
        }),
        "[2, 11/5) garderait sa coupe sans plus tenir le fondu"
    );
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(2, 3)?, span(5, 6)?],
        "rien d'écrit"
    );
    timeline.check_invariants()
}

#[test]
fn lift_of_an_empty_interval_of_the_track_changes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, clip) = placed(&mut timeline, 2, 2)?;
    timeline.lift(track, span(0, 2)?)?;
    timeline.lift(track, span(4, 9)?)?;
    assert_eq!(spans(&timeline, track)?, [span(2, 4)?]);
    assert_eq!(timeline.remove_clip(clip.id), Some(clip));
    timeline.check_invariants()
}

#[test]
fn lift_leaves_the_layers_of_a_text_track_in_place() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T")?;
    let clip = seconds_at(&mut timeline, 0, 6)?;
    timeline.add_clip(text, clip)?;
    for (at, seconds) in [(1, 1), (2, 1), (5, 1)] {
        let layer = layer_at(&mut timeline.ids, at, seconds)?;
        track_mut(&mut timeline, text)?.add_layer(layer)?;
    }
    timeline.lift(text, span(2, 4)?)?;
    assert_eq!(spans(&timeline, text)?, [span(0, 2)?, span(4, 6)?]);
    assert_eq!(
        layer_spans(&timeline, text)?,
        [span(1, 2)?, span(2, 3)?, span(5, 6)?],
        "le calque dans l'intervalle reste : rien ne bouge"
    );
    timeline.check_invariants()
}

#[test]
fn lift_refuses_a_locked_or_unknown_track_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, second, third]) = three_faded(&mut timeline)?;
    track_mut(&mut timeline, track)?.locked = true;
    assert_eq!(
        timeline.lift(track, span(1, 5)?),
        Err(Error::TrackLocked { track })
    );
    let unknown: TrackId = timeline.fresh()?;
    assert_eq!(
        timeline.lift(unknown, span(1, 5)?),
        Err(Error::UnknownTrack { track: unknown })
    );
    let kept: Vec<Clip> = track_of(&timeline, track)?
        .clips()
        .values()
        .cloned()
        .collect();
    assert_eq!(kept, [first, second, third], "rien d'écrit");
    timeline.check_invariants()
}

#[test]
fn lift_covering_the_end_of_the_timeline_shortens_it() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _) = three_faded(&mut timeline)?;
    timeline.lift(track, span(5, 9)?)?;
    assert_eq!(timeline.duration(), seconds(5)?);
    assert_eq!(
        track_of(&timeline, track)?.transition_at(seconds(4)?),
        Some(&fade(1, 2)?),
        "[4, 5) garde sa coupe et tient le fondu"
    );
    timeline.check_invariants()
}
