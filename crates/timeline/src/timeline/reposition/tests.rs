//! La piste de trois clips que `move_clip`, `slip`, `slide` et `property`
//! replacent, et la façon commune de la relire.

use crate::catalog::MediaCatalog;
use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{MediaId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::timeline::Timeline;
use crate::timeline::tests::{seconds, seconds_at};
use crate::track::{Track, TrackKind};
use crate::transition::{Transition, TransitionKind};

use super::*;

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

pub(super) fn fade(num: i64, den: u32) -> Result<Transition, Error> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(num, den)?,
    })
}

/// `[0, 2)` sur la source `[1, 3)`, `[2, 5)` sur `[1, 4)`, `[5, 8)` sur
/// `[1, 4)` : adjacents, tous trois du même média de six secondes, chaque
/// source avec une seconde de marge avant et deux après.
pub(super) fn three(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3], MediaRef), Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut first = seconds_at(timeline, 0, 2)?;
    first.source = span(1, 3)?;
    let mut middle = seconds_at(timeline, 2, 3)?;
    middle.source = span(1, 4)?;
    middle.media = first.media;
    let mut last = seconds_at(timeline, 5, 3)?;
    last.source = span(1, 4)?;
    last.media = first.media;
    for clip in [first.clone(), middle.clone(), last.clone()] {
        timeline.add_clip(track, clip)?;
    }
    Ok((track, [first.clone(), middle, last], media(first.media, 6)?))
}

/// Les trois clips, un fondu d'une demi-seconde sur la coupe en 2 s et
/// d'un quart sur celle en 5 s.
pub(super) fn faded(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3], MediaRef), Error> {
    let (track, clips, media) = three(timeline)?;
    let placed = track_mut(timeline, track)?;
    placed.set_transition(seconds(2)?, fade(1, 2)?)?;
    placed.set_transition(seconds(5)?, fade(1, 4)?)?;
    Ok((track, clips, media))
}

pub(super) fn catalog(media: MediaRef) -> MediaCatalog {
    [media].into_iter().collect()
}

/// Le refus d'une source de `clip` poussée hors de son média.
pub(super) fn exhausted(clip: &Clip) -> Error {
    Error::SourceExhausted {
        clip: clip.id,
        media: clip.media,
    }
}
