use crate::error::{Error, NestError};
use crate::frame_rate::FrameRate;
use crate::ids::{IdGen, MediaId};
use crate::timeline::tests::{seconds, seconds_at, settings};
use crate::track::{Track, TrackKind};

use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un contenu d'une piste vidéo et d'une piste son, chacune d'un clip.
fn content(ids: &mut IdGen) -> Result<Nest, Error> {
    let mut video = Track::new(ids.fresh()?, TrackKind::Video, "V1");
    let mut scratch = crate::Timeline::new(settings()?);
    let mut clip = seconds_at(&mut scratch, 0, 2)?;
    clip.id = ids.fresh()?;
    video.add_clip(clip.clone())?;
    let mut sound = Track::new(ids.fresh()?, TrackKind::Audio, "A1");
    clip.id = ids.fresh()?;
    clip.position = seconds(1)?;
    sound.add_clip(clip)?;
    Nest::new(vec![video, sound])
}

#[test]
fn a_nest_is_read_back_as_written() -> TestResult {
    let nest = content(&mut IdGen::new())?;
    let json = serde_json::to_string(&nest)?;
    assert_eq!(serde_json::from_str::<Nest>(&json)?, nest);
    Ok(())
}

#[test]
fn a_nest_lasts_until_its_last_clip_and_reads_as_a_picture_with_sound() -> TestResult {
    let mut ids = IdGen::new();
    let nest = content(&mut ids)?;
    let id: MediaId = ids.fresh()?;
    let media = nest.media_ref(id, FrameRate::FPS_25);
    assert_eq!(media.duration, seconds(3)?);
    assert!(media.has_video);
    assert_eq!(media.audio_channels, 2);
    assert_eq!(media.frame_rate, Some(FrameRate::FPS_25));
    Ok(())
}

#[test]
fn a_nest_without_clips_or_with_a_clip_twice_is_refused_at_reading() -> TestResult {
    let mut ids = IdGen::new();
    let nest = content(&mut ids)?;
    let empty = serde_json::json!({ "tracks": [] });
    let refused = serde_json::from_value::<Nest>(empty).map_err(|error| error.to_string());
    assert_eq!(refused, Err(NestError::Empty.to_string()));
    let mut twice = serde_json::to_value(&nest)?;
    let first = twice["tracks"][0]["clips"][0]["id"].clone();
    twice["tracks"][1]["clips"][0]["id"] = first;
    assert!(serde_json::from_value::<Nest>(twice).is_err());
    Ok(())
}

#[test]
fn a_nest_mounts_alone_with_its_clips_and_tracks() -> TestResult {
    let nest = content(&mut IdGen::new())?;
    let mut mounted = nest.timeline(settings()?)?;
    mounted.check_invariants()?;
    assert_eq!(mounted.tracks(), nest.tracks());
    let fresh: crate::ClipId = mounted.fresh()?;
    let taken = nest
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values());
    assert!(
        taken.into_iter().all(|clip| clip.id < fresh),
        "rien ne ressert"
    );
    Ok(())
}
