//! Les images clés d'un clip qu'on coupe, rogne ou accélère (SV-422) :
//! à chaque instant qui reste, la même trame de la source a la même
//! pose qu'avant.

use crate::animated::{Animated, Ease, Keyframe, Keys};
use crate::ids::IdGen;
use crate::level::Level;
use crate::ratio::Ratio;
use crate::trim::Edge;

use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn seconds(num: i64) -> Result<Timecode, Error> {
    Timecode::new(num, 1)
}

/// Huit secondes de source d'un média de dix, posées à 10 s, l'opacité
/// montant de 0 à 80 entre 0 s et 8 s du clip.
fn rising() -> Result<(Clip, MediaRef), Box<dyn std::error::Error>> {
    let mut ids = IdGen::new();
    let media = MediaRef {
        id: ids.fresh()?,
        duration: seconds(10)?,
        has_video: true,
        audio_channels: 0,
        frame_rate: None,
    };
    let source = TimeRange::new(seconds(0)?, seconds(8)?)?;
    let mut clip = Clip::new(ids.fresh()?, &media, source, seconds(10)?)?;
    let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn std::error::Error>> {
        Ok(Keyframe {
            at: seconds(at)?,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    clip.transform.opacity = Animated::Keyed {
        keys: Keys::new(vec![key(0, 0)?, key(8, 80)?])?,
    };
    // Le flou suit les mêmes règles (SV-446) : il porte les mêmes images clés.
    clip.video_effects.blur = clip.transform.opacity.clone();
    Ok((clip, media))
}

/// L'opacité de `clip` quand il joue l'instant `source` de son média.
fn opacity_on(clip: &Clip, source: Timecode) -> Result<i64, Error> {
    let offset = source
        .checked_sub(clip.source.start())?
        .checked_div(clip.speed)?;
    Ok(i64::from(clip.transform.at(offset)?.opacity.value()))
}

#[test]
fn both_halves_of_a_split_show_each_source_frame_as_before() -> TestResult {
    let (clip, _) = rising()?;
    let Some((left, right)) = clip.split_at(seconds(13)?)? else {
        return Err("la coupe tombe dans le clip".into());
    };
    for second in [0, 2, 3] {
        assert_eq!(opacity_on(&left, seconds(second)?)?, second * 10);
    }
    for second in [3, 5, 8] {
        assert_eq!(opacity_on(&right, seconds(second)?)?, second * 10);
    }
    assert_eq!(right.video_effects.blur, right.transform.opacity);
    assert_eq!(
        right.transform.opacity.keys().len(),
        2,
        "la coupure, puis 8 s"
    );
    Ok(())
}

#[test]
fn trimming_the_head_moves_the_keys_with_the_image() -> TestResult {
    let (clip, media) = rising()?;
    let trimmed = clip.trimmed(Edge::In, seconds(2)?, &media)?;
    assert_eq!(opacity_on(&trimmed, seconds(2)?)?, 20);
    assert_eq!(opacity_on(&trimmed, seconds(6)?)?, 60);
    assert_eq!(trimmed.video_effects.blur, trimmed.transform.opacity);
    let back = trimmed.trimmed(Edge::In, seconds(-2)?, &media)?;
    assert_eq!(back.transform, clip.transform, "rien de perdu");
    let tail = clip.trimmed(Edge::Out, seconds(-2)?, &media)?;
    assert_eq!(tail.transform, clip.transform);
    Ok(())
}

#[test]
fn a_new_speed_keeps_the_keys_on_their_source_frames() -> TestResult {
    let (mut clip, _) = rising()?;
    let base = std::num::NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = crate::TimelineSettings::new(base, crate::FrameRate::FPS_25, (320, 240))?;
    let mut timeline = crate::Timeline::new(settings);
    let track = timeline.add_track(crate::TrackKind::Video, "V")?;
    clip.id = timeline.fresh()?;
    timeline.add_clip(track, clip.clone())?;
    timeline.set_speed(clip.id, Ratio::new(2, 1)?)?;
    let Some((_, fast)) = timeline.clip(clip.id) else {
        return Err("le clip reste posé".into());
    };
    assert_eq!(
        fast.transform.opacity.keys().last().map(|key| key.at),
        Some(seconds(4)?)
    );
    for second in [0, 4, 6] {
        assert_eq!(opacity_on(fast, seconds(second)?)?, second * 10);
    }
    assert_eq!(fast.video_effects.blur, fast.transform.opacity);
    Ok(())
}
