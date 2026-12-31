//! Les images d'un suivi rapportées aux clips de leur média (SV-486).

use std::error::Error as StdError;
use std::num::NonZeroU32;

use svarog_timeline::{Clip, FrameRate, MediaRef, Ratio, TimelineSettings, TrackKind};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le sujet, au même cadre à chaque image.
const FACE: Area = Area {
    x: 40,
    y: 20,
    w: 20,
    h: 10,
};

/// Dix images à 10 i/s, le même cadre partout.
fn still() -> Result<Track, Box<dyn StdError>> {
    Ok(Track {
        fps: Timecode::new(10, 1)?,
        frames: (0..10).map(|frame| (frame, vec![FACE])).collect(),
    })
}

/// Une timeline où un média est pris de 0,4 à 0,8 s, posé à 5 s,
/// joué deux fois plus vite.
fn cut() -> Result<(Timeline, ClipId, MediaId), Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_080, 1_920))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "Vidéo")?;
    let shown: MediaId = timeline.fresh()?;
    let media = MediaRef {
        id: shown,
        duration: Timecode::new(1, 1)?,
        has_video: true,
        audio_channels: 0,
        frame_rate: None,
    };
    let source = TimeRange::new(Timecode::new(4, 10)?, Timecode::new(4, 10)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(5, 1)?)?;
    clip.speed = Ratio::new(2, 1)?;
    let id = clip.id;
    timeline.add_clip(video, clip)?;
    Ok((timeline, id, shown))
}

#[test]
fn frames_follow_the_trim_and_the_speed_of_the_clip_that_shows_their_media() -> TestResult {
    let (timeline, clip, media) = cut()?;
    let zones = zones(&still()?, &timeline, Some(media));
    // Les images 4 à 7, jointes : 0,4 s de source, 0,2 s à double vitesse.
    let during = TimeRange::new(Timecode::new(5, 1)?, Timecode::new(2, 10)?)?;
    assert_eq!(
        zones,
        [Avoid {
            area: FACE,
            clip: Some(clip),
            during: Some(during),
        }]
    );
    Ok(())
}

#[test]
fn without_a_media_frame_zero_is_the_start_of_the_timeline() -> TestResult {
    let (timeline, ..) = cut()?;
    let zones = zones(&still()?, &timeline, None);
    let during = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    assert_eq!(zones.len(), 1);
    assert_eq!(zones[0].during, Some(during));
    Ok(())
}

#[test]
fn a_media_no_clip_shows_gives_no_zone() -> TestResult {
    let (mut timeline, ..) = cut()?;
    let other: MediaId = timeline.fresh()?;
    assert!(zones(&still()?, &timeline, Some(other)).is_empty());
    Ok(())
}
