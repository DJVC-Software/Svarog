//! Les tests de l'opération, et la piste de trois clips que `plan`,
//! `transitions` et `property` rognent aussi, relue de la même façon.

use crate::clip::Clip;
use crate::ids::{MediaId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
use crate::track::Track;

use super::*;

type TestResult = Result<(), Error>;

pub(super) fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
    timeline.track(id).ok_or(Error::UnknownTrack { track: id })
}

pub(super) fn track_mut(timeline: &mut Timeline, id: TrackId) -> Result<&mut Track, Error> {
    timeline
        .track_mut(id)
        .ok_or(Error::UnknownTrack { track: id })
}

/// Les clips de la piste, dans l'ordre de l'index.
pub(super) fn clips_of(timeline: &Timeline, id: TrackId) -> Result<Vec<Clip>, Error> {
    Ok(track_of(timeline, id)?.clips().values().cloned().collect())
}

/// Intervalles des clips de la piste, dans l'ordre de l'index.
pub(super) fn spans(timeline: &Timeline, id: TrackId) -> Result<Vec<TimeRange>, Error> {
    clips_of(timeline, id)?
        .iter()
        .map(Clip::timeline_range)
        .collect()
}

/// `[start, end)` en secondes entières.
pub(super) fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
    TimeRange::between(seconds(start)?, seconds(end)?)
}

/// Le média `id`, muet, de `duration` secondes.
pub(super) fn media(id: MediaId, duration: i64) -> Result<MediaRef, Error> {
    Ok(MediaRef {
        id,
        duration: seconds(duration)?,
        has_video: true,
        audio_channels: 0,
        frame_rate: None,
    })
}

/// `[0, 2)`, `[2, 5)` sur la source `[1, 4)`, `[5, 6)` : adjacents, tous
/// trois du même média de six secondes.
pub(super) fn three(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3], MediaRef), Error> {
    let (track, first) = placed(timeline, 0, 2)?;
    let mut middle = seconds_at(timeline, 2, 3)?;
    middle.source = span(1, 4)?;
    middle.media = first.media;
    let mut last = seconds_at(timeline, 5, 1)?;
    last.media = first.media;
    timeline.add_clip(track, middle.clone())?;
    timeline.add_clip(track, last.clone())?;
    Ok((track, [first.clone(), middle, last], media(first.media, 6)?))
}

pub(super) fn trim(edge: Edge, delta: i64, mode: TrimMode) -> Result<Trim, Error> {
    let delta = seconds(delta)?;
    Ok(Trim { edge, delta, mode })
}

#[test]
fn trim_in_plain_moves_the_start_and_the_source_and_nothing_else() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    timeline.trim(middle.id, trim(Edge::In, 1, TrimMode::Plain)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(3, 5)?, span(5, 6)?],
        "l'entrée recule, la sortie reste, un trou s'ouvre"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips[1].source, span(2, 4)?, "la source avance d'autant");
    assert_eq!(
        (clips[0].clone(), clips[2].clone()),
        (first, last),
        "voisins en place"
    );
    assert_eq!(timeline.duration(), seconds(6)?);
    timeline.trim(middle.id, trim(Edge::In, -1, TrimMode::Plain)?, &media)?;
    assert_eq!(clips_of(&timeline, track)?[1], middle, "l'index a suivi");
    timeline.check_invariants()
}

#[test]
fn trim_out_plain_moves_the_end_and_the_source_and_nothing_else() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    timeline.trim(middle.id, trim(Edge::Out, -1, TrimMode::Plain)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(2, 4)?, span(5, 6)?],
        "la sortie avance, l'entrée reste, un trou s'ouvre"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips[1].source, span(1, 3)?, "la source finit plus tôt");
    assert_eq!(
        (clips[0].clone(), clips[2].clone()),
        (first, last),
        "voisins en place"
    );
    assert_eq!(timeline.duration(), seconds(6)?);
    timeline.trim(middle.id, trim(Edge::Out, 1, TrimMode::Plain)?, &media)?;
    assert_eq!(clips_of(&timeline, track)?[1], middle, "la sortie revient");
    timeline.check_invariants()
}

#[test]
fn trim_in_ripple_keeps_the_position_and_moves_what_follows_by_what_the_clip_loses() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    timeline.trim(middle.id, trim(Edge::In, 1, TrimMode::Ripple)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(2, 4)?, span(4, 5)?],
        "le clip garde sa place et perd une seconde, ce qui suit avance"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips[1].source, span(2, 4)?, "la source avance d'autant");
    assert_eq!(clips[0], first, "ce qui précède ne bouge pas");
    assert_eq!((clips[2].id, clips[2].source), (last.id, last.source));
    assert_eq!(timeline.duration(), seconds(5)?);
    timeline.trim(middle.id, trim(Edge::In, -1, TrimMode::Ripple)?, &media)?;
    assert_eq!(
        clips_of(&timeline, track)?,
        [first, middle, last],
        "revient"
    );
    timeline.check_invariants()
}

#[test]
fn trim_out_ripple_moves_the_end_and_what_follows_with_it() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    timeline.trim(middle.id, trim(Edge::Out, 2, TrimMode::Ripple)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(2, 7)?, span(7, 8)?],
        "la sortie recule, ce qui suit recule d'autant"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(
        clips[1].source,
        span(1, 6)?,
        "la source s'étend d'autant, jusqu'à la fin du média"
    );
    assert_eq!(clips[0], first);
    assert_eq!(timeline.duration(), seconds(8)?);
    // L'index a suivi ce qui a reculé.
    let moved = timeline.remove_clip(last.id);
    assert_eq!(moved.clone().map(|clip| clip.position), seconds(7).ok());
    timeline.add_clip(track, moved.ok_or(Error::UnknownClip { clip: last.id })?)?;
    timeline.trim(middle.id, trim(Edge::Out, -2, TrimMode::Ripple)?, &media)?;
    assert_eq!(
        clips_of(&timeline, track)?,
        [first, middle, last],
        "revient"
    );
    timeline.check_invariants()
}

#[test]
fn trim_refuses_a_locked_track() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = three(&mut timeline)?;
    let was = clips_of(&timeline, track)?;
    track_mut(&mut timeline, track)?.locked = true;
    let refused = timeline.trim(middle.id, trim(Edge::Out, 1, TrimMode::Ripple)?, &media);
    assert_eq!(refused, Err(Error::TrackLocked { track }));
    assert_eq!(clips_of(&timeline, track)?, was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn trim_refuses_an_unknown_clip() -> TestResult {
    let mut timeline = timeline()?;
    let (track, _, media) = three(&mut timeline)?;
    let was = clips_of(&timeline, track)?;
    let unknown: ClipId = timeline.fresh()?;
    let refused = timeline.trim(unknown, trim(Edge::Out, 1, TrimMode::Ripple)?, &media);
    assert_eq!(refused, Err(Error::UnknownClip { clip: unknown }));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("clip ClipId(7) inconnu".to_owned())
    );
    assert_eq!(clips_of(&timeline, track)?, was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn trim_by_a_zero_delta_changes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = three(&mut timeline)?;
    let was = track_of(&timeline, track)?.clone();
    timeline.trim(middle.id, trim(Edge::In, 0, TrimMode::Plain)?, &media)?;
    timeline.trim(middle.id, trim(Edge::Out, 0, TrimMode::Ripple)?, &media)?;
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}
