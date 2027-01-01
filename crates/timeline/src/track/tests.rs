//! Les tests de la racine — une piste neuve, sa fin — et les aides que
//! les sous-modules d'écriture reprennent : la même piste, les mêmes clips,
//! le même calque.

use crate::color::Rgba;
use crate::error::Error;
use crate::ids::{IdGen, LayerId};
use crate::ratio::Ratio;
use crate::text_style::{Align, TextStyle};

use super::*;

type TestResult = Result<(), Error>;

/// Clip de `seconds` secondes, source depuis zéro, posé à `at` secondes.
pub(super) fn seconds_at(ids: &mut IdGen, at: i64, seconds: i64) -> Result<Clip, Error> {
    Ok(Clip {
        id: ids.fresh()?,
        media: ids.fresh()?,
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

/// Clip d'une seconde, source depuis zéro, posé à `at` secondes.
pub(super) fn second_at(ids: &mut IdGen, at: i64) -> Result<Clip, Error> {
    seconds_at(ids, at, 1)
}

pub(super) fn track(ids: &mut IdGen) -> Result<Track, Error> {
    Ok(Track::new(ids.fresh()?, TrackKind::Video, "V1"))
}

pub(super) fn text_track(ids: &mut IdGen) -> Result<Track, Error> {
    Ok(Track::new(ids.fresh()?, TrackKind::Text, "T1"))
}

/// Calque « Bonjour » sous `id`, visible sur `range`.
pub(crate) fn layer_on(id: LayerId, range: TimeRange) -> Result<TextLayer, Error> {
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: crate::Finish::default(),
    };
    TextLayer::new(id, range, "Bonjour", style)
}

/// Calque de `seconds` secondes visible depuis `at` secondes.
pub(crate) fn layer_at(ids: &mut IdGen, at: i64, seconds: i64) -> Result<TextLayer, Error> {
    let range = TimeRange::new(Timecode::new(at, 1)?, Timecode::new(seconds, 1)?)?;
    layer_on(ids.fresh()?, range)
}

/// Piste portant un clip par `(at, seconds)`, dans cet ordre.
pub(super) fn tiled(ids: &mut IdGen, spans: &[(i64, i64)]) -> Result<(Track, Vec<Clip>), Error> {
    let mut track = track(ids)?;
    let mut clips = Vec::with_capacity(spans.len());
    for &(at, seconds) in spans {
        let clip = seconds_at(ids, at, seconds)?;
        track.add_clip(clip.clone())?;
        clips.push(clip);
    }
    Ok((track, clips))
}

#[test]
fn new_gives_an_empty_audible_unlocked_track() -> TestResult {
    let mut ids = IdGen::new();
    let id: TrackId = ids.fresh()?;
    let track = Track::new(id, TrackKind::Audio, "A1");
    assert_eq!((track.id(), track.kind()), (id, TrackKind::Audio));
    assert_eq!(track.name, "A1");
    assert!(!track.muted && !track.locked);
    assert!(track.clips().is_empty());
    assert!(track.transitions.is_empty());
    assert_eq!(track.layers().count(), 0);
    assert_eq!(track.end(), None);
    track.check_invariants()
}

#[test]
fn end_is_the_end_of_the_last_clip_or_layer() -> TestResult {
    let mut ids = IdGen::new();
    let (track, _) = tiled(&mut ids, &[(0, 1), (3, 2)])?;
    assert_eq!(track.end(), Some(Timecode::new(5, 1)?));
    let mut text = text_track(&mut ids)?;
    text.add_layer(layer_at(&mut ids, 1, 3)?)?;
    assert_eq!(text.end(), Some(Timecode::new(4, 1)?), "un calque seul");
    text.add_clip(second_at(&mut ids, 0)?)?;
    assert_eq!(
        text.end(),
        Some(Timecode::new(4, 1)?),
        "le calque finit après"
    );
    text.add_clip(seconds_at(&mut ids, 4, 2)?)?;
    assert_eq!(
        text.end(),
        Some(Timecode::new(6, 1)?),
        "le clip finit après"
    );
    Ok(())
}
