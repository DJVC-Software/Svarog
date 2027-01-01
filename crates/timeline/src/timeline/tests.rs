//! Les tests de la racine, et les aides que les sous-modules reprennent :
//! les mêmes réglages, la même timeline, les mêmes clips.

use std::num::NonZeroU32;

use crate::clip::Clip;
use crate::frame_rate::FrameRate;
use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// Ce que dure une trame de `settings()` en ticks de 48 kHz : 25 i/s sur
/// une base de 48 kHz.
///
/// Depuis SV-266, toute borne de clip ou de calque doit tomber sur la
/// trame ; les tirages des propriétés, qui piochaient au tick, piochent
/// désormais en trames et multiplient par ce pas. Un tirage au tick ne
/// mesurerait plus les opérations : il ne mesurerait que le refus.
pub(crate) const FRAME_TICKS: i64 = 48_000 / 25;

/// `frames` trames de `settings()`, en ticks de 48 kHz.
pub(crate) const fn frame_ticks(frames: i64) -> i64 {
    frames * FRAME_TICKS
}

/// 1080p à 25 i/s sur une base de 48 kHz.
pub(super) fn settings() -> Result<TimelineSettings, Error> {
    TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?,
        FrameRate::FPS_25,
        (1_920, 1_080),
    )
}

pub(super) fn timeline() -> Result<Timeline, Error> {
    Ok(Timeline::new(settings()?))
}

pub(super) fn seconds(num: i64) -> Result<Timecode, Error> {
    Timecode::new(num, 1)
}

/// Clip de `seconds` secondes, source depuis zéro, posé à `at` secondes,
/// aux identifiants de la timeline.
pub(super) fn seconds_at(timeline: &mut Timeline, at: i64, seconds: i64) -> Result<Clip, Error> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(seconds, 1)?)?,
        position: Timecode::new(at, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: crate::Volume::UNITY,
        fade_in: crate::Timecode::ZERO,
        fade_out: crate::Timecode::ZERO,
        pan: crate::Pan::CENTER,
        effects: crate::ClipEffects::NEUTRAL,
        transform: crate::Transform::IDENTITY,
        color: crate::ColorGrade::NEUTRAL,
        motion: crate::Motion::STILL,
        video_effects: crate::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: crate::Stabilization::OFF,
    })
}

/// Calque « Bonjour » visible sur `[start, start + duration)`, chaque
/// borne écrite en fraction, aux identifiants de la timeline.
pub(super) fn text_layer(
    timeline: &mut Timeline,
    start: (i64, u32),
    duration: (i64, u32),
) -> Result<crate::text_layer::TextLayer, Error> {
    let range = TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )?;
    crate::track::tests::layer_on(timeline.fresh()?, range)
}

/// Une piste vidéo et un clip de `seconds` secondes posé à `at` dessus.
pub(super) fn placed(
    timeline: &mut Timeline,
    at: i64,
    seconds: i64,
) -> Result<(TrackId, Clip), Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let clip = seconds_at(timeline, at, seconds)?;
    timeline.add_clip(track, clip.clone())?;
    Ok((track, clip))
}

#[test]
fn new_gives_an_empty_timeline_that_keeps_its_settings() -> TestResult {
    let timeline = timeline()?;
    assert_eq!(timeline.settings(), settings()?);
    assert_eq!(timeline.settings().resolution(), (1_920, 1_080));
    assert!(timeline.tracks().is_empty());
    assert_eq!(timeline.markers().iter().count(), 0);
    assert_eq!(timeline.regions().iter().count(), 0);
    assert_eq!(timeline.link_groups().count(), 0);
    timeline.check_invariants()
}

#[test]
fn duration_of_an_empty_timeline_is_zero() -> TestResult {
    let mut timeline = timeline()?;
    assert_eq!(timeline.duration(), Timecode::new(0, 1)?);
    timeline.add_track(TrackKind::Audio, "A1")?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(0, 48_000)?,
        "une piste vide n'ajoute rien"
    );
    Ok(())
}

#[test]
fn adding_a_clip_updates_the_duration() -> TestResult {
    let mut timeline = timeline()?;
    let (track, first) = placed(&mut timeline, 1, 2)?;
    assert_eq!(timeline.duration(), Timecode::new(3, 1)?);
    let later = seconds_at(&mut timeline, 5, 1)?;
    timeline.add_clip(track, later.clone())?;
    assert_eq!(timeline.duration(), Timecode::new(6, 1)?);
    assert_eq!(timeline.remove_clip(later.id), Some(later));
    assert_eq!(
        timeline.duration(),
        Timecode::new(3, 1)?,
        "et le retrait aussi"
    );
    assert_eq!(timeline.remove_clip(first.id), Some(first));
    assert_eq!(timeline.duration(), Timecode::new(0, 1)?);
    Ok(())
}

#[test]
fn duration_is_the_latest_end_across_tracks_clips_and_layers() -> TestResult {
    let mut timeline = timeline()?;
    placed(&mut timeline, 0, 4)?;
    let (_, short) = placed(&mut timeline, 1, 1)?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(4, 1)?,
        "la plus longue piste"
    );
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let layer = crate::track::tests::layer_at(&mut timeline.ids, 5, 2)?;
    timeline
        .track_mut(text)
        .ok_or(Error::UnknownTrack { track: text })?
        .add_layer(layer)?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(7, 1)?,
        "un calque compte"
    );
    assert_eq!(short.timeline_range()?.end(), Timecode::new(2, 1)?);
    Ok(())
}

#[test]
fn duration_never_goes_below_zero() -> TestResult {
    let mut timeline = timeline()?;
    placed(&mut timeline, -3, 1)?;
    assert_eq!(timeline.duration(), Timecode::new(0, 1)?);
    placed(&mut timeline, -1, 2)?;
    assert_eq!(
        timeline.duration(),
        Timecode::new(1, 1)?,
        "ce qui déborde après zéro compte"
    );
    Ok(())
}

#[test]
fn fresh_draws_from_the_same_counter_as_add_track() -> TestResult {
    let mut timeline = timeline()?;
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let clip: crate::ids::ClipId = timeline.fresh()?;
    let marker: crate::ids::MarkerId = timeline.fresh()?;
    assert_eq!(
        format!("{track:?} {clip:?} {marker:?}"),
        "TrackId(0) ClipId(1) MarkerId(2)"
    );
    let other = Timeline::new(settings()?).add_track(TrackKind::Video, "V1")?;
    assert_eq!(other, track, "deux timelines neuves nomment pareil");
    Ok(())
}
