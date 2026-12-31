//! Les voix d'une scène lue comme la ressource du projet la donne : une
//! vidéo sonore, une voix et un bruitage sur deux pistes audio.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use serde_json::json;
use svarog_timeline::{
    Clip, ClipId, FrameRate, IdGen, Level, MediaId, MediaRef, Pan, Ratio, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackId, TrackKind, Volume,
};

use super::{Voice, samples, voices};
use crate::domain::playback::{Fallback, Source};
use crate::domain::scene::{Current, Scene};

type TestResult = Result<(), Box<dyn StdError>>;
type Built<T> = Result<T, Box<dyn StdError>>;

fn at(num: i64, den: u32) -> Built<Timecode> {
    Ok(Timecode::new(num, den)?)
}

/// Le montage : la vidéo sur `[0, 2)`, la voix sur `[1, 3)` lue de 2 s,
/// le bruitage sur `[0, 1)` ; `tune` appliqué, puis lu en scène.
fn scene(tune: impl FnOnce(&mut Timeline, [TrackId; 3]) -> TestResult) -> Built<Scene> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let mut timeline = Timeline::new(TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?);
    let tracks = [
        timeline.add_track(TrackKind::Video, "V1")?,
        timeline.add_track(TrackKind::Audio, "voix")?,
        timeline.add_track(TrackKind::Audio, "bruitage")?,
    ];
    let mut ids = IdGen::new();
    let placed = [(0, 0, 2), (1, 2, 2), (0, 0, 1)];
    for (track, (position, start, length)) in tracks.iter().zip(placed) {
        let id: MediaId = ids.fresh()?;
        let media = MediaRef {
            id,
            duration: at(10, 1)?,
            has_video: false,
            audio_channels: 2,
            frame_rate: None,
        };
        let source = TimeRange::new(at(start, 1)?, at(length, 1)?)?;
        let clip = Clip::new(timeline.fresh()?, &media, source, at(position, 1)?)?;
        timeline.add_clip(*track, clip)?;
    }
    tune(&mut timeline, tracks)?;
    let current: Current = serde_json::from_value(json!({ "timeline": timeline, "media": [] }))?;
    Ok(current.into())
}

/// Chaque média décodé, au fichier `<id>.wav`.
fn decoded(scene: &Scene) -> Vec<Source> {
    let lanes = scene.lanes().iter();
    let blocks = lanes.flat_map(|lane| lane.clips.items());
    blocks
        .filter_map(|block| block.media.clone())
        .map(|media| Source {
            file: Some(format!("{media}.wav")),
            media,
        })
        .collect()
}

/// Le clip de la piste `track`, retouché par `tune`.
fn retouched(
    timeline: &mut Timeline,
    track: TrackId,
    tune: impl FnOnce(&mut Clip) -> TestResult,
) -> TestResult {
    let id: ClipId = timeline
        .track(track)
        .and_then(|track| track.clips().values().next())
        .ok_or("clip absent")?
        .id;
    let mut clip = timeline.remove_clip(id).ok_or("clip non retiré")?;
    tune(&mut clip)?;
    timeline.add_clip(track, clip)?;
    Ok(())
}

/// Les voix de `scene`, toutes ses sources décodées et rien dans la tige.
fn heard(scene: &Scene) -> Vec<Voice> {
    voices(scene, &decoded(scene), &[])
}

/// Tue : une borne comptée en trames plutôt qu'en échantillons, le
/// début de la source oublié, un clip vidéo tenu pour muet.
#[test]
fn every_sounding_clip_is_a_voice_at_its_samples() -> TestResult {
    let voices = heard(&scene(|_, _| Ok(()))?);
    let bounds: Vec<_> = voices.iter().map(|v| (v.start, v.end, v.offset)).collect();
    assert_eq!(
        bounds,
        [(0, 96_000, 0), (48_000, 144_000, 96_000), (0, 48_000, 0)]
    );
    assert!(voices.iter().all(|voice| close(voice.gains, [1.0, 1.0])));
    Ok(())
}

/// Tue : le volume de la piste ou du clip oublié, un panoramique aux
/// canaux échangés.
#[test]
fn the_clip_and_track_levels_and_pans_multiply() -> TestResult {
    let scene = scene(|timeline, [_, voice, _]| {
        let track = timeline.track_mut(voice).ok_or("piste")?;
        (track.volume, track.pan) = (Volume::new(50)?, Pan::new(-100)?);
        retouched(timeline, voice, |clip| {
            (clip.volume, clip.pan) = (Volume::new(200)?, Pan::new(-50)?);
            Ok(())
        })
    })?;
    let gains = heard(&scene)[1].gains;
    assert!(close(gains, [1.0, 0.0]), "{gains:?}");
    Ok(())
}

/// LE CRITÈRE de la lecture (SV-485) : une piste guide, qu'aucun rendu ne
/// porte, se mixe en direct comme les autres, à sa place et à son niveau.
#[test]
fn a_guide_track_is_mixed_in_the_live_playback() -> TestResult {
    let scene = scene(|timeline, [_, _, effects]| {
        timeline.track_mut(effects).ok_or("piste")?.guide = true;
        Ok(())
    })?;
    assert!(scene.lanes()[2].guide, "la scène lit le guide du projet");
    let voices = heard(&scene);
    let guide = voices.get(2).ok_or("le guide ne se mixe pas")?;
    assert_eq!((guide.start, guide.end), (0, 48_000));
    assert!(close(guide.gains, [1.0, 1.0]));
    Ok(())
}

/// Deux paires de gains égales au millionième.
fn close(left: [f32; 2], right: [f32; 2]) -> bool {
    left.iter().zip(right).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Tue : une rampe à l'envers, un fondu de sortie compté depuis le début.
#[test]
fn fades_ramp_from_silence_to_full_and_back() -> TestResult {
    let scene = scene(|timeline, [_, voice, _]| {
        retouched(timeline, voice, |clip| {
            (clip.fade_in, clip.fade_out) = (at(1, 2)?, at(1, 4)?);
            Ok(())
        })
    })?;
    let voice = &heard(&scene)[1];
    assert_eq!((voice.rise, voice.fall), (24_000, 12_000));
    assert!(voice.faded(48_000).abs() < 1e-6);
    assert!((voice.faded(60_000) - 0.5).abs() < 1e-6);
    assert!((voice.faded(100_000) - 1.0).abs() < 1e-6);
    assert!((voice.faded(138_000) - 0.5).abs() < 1e-6);
    Ok(())
}

/// Tue : une piste muette, hors solo, un clip désactivé ou figé mixés.
#[test]
fn muted_unsoloed_disabled_and_frozen_clips_are_silent() -> TestResult {
    let scene = scene(|timeline, [video, voice, noise]| {
        timeline.track_mut(noise).ok_or("piste")?.solo = true;
        retouched(timeline, noise, |clip| {
            clip.enabled = false;
            Ok(())
        })?;
        timeline.track_mut(voice).ok_or("piste")?.solo = true;
        timeline.track_mut(video).ok_or("piste")?.muted = true;
        Ok(())
    })?;
    let voices = heard(&scene);
    assert_eq!(voices.len(), 1, "la voix seule, en solo : {voices:?}");
    assert_eq!(voices[0].offset, 96_000);
    Ok(())
}

/// Tue : un clip à effets, ralenti ou à l'envers mixé sans eux, un clip
/// de la tige entendu deux fois, une source pas encore décodée lue.
#[test]
fn what_the_server_renders_or_has_not_decoded_is_not_mixed() -> TestResult {
    let scene = scene(|timeline, [video, voice, noise]| {
        retouched(timeline, video, |clip| {
            clip.effects.high = Level::new(3)?;
            Ok(())
        })?;
        retouched(timeline, noise, |clip| {
            clip.speed = Ratio::new(1, 2)?;
            Ok(())
        })?;
        retouched(timeline, voice, |clip| {
            clip.reverse = true;
            Ok(())
        })
    })?;
    assert!(heard(&scene).is_empty());
    let plain = self::scene(|_, _| Ok(()))?;
    let voice = &plain.lanes()[1].clips.items()[0];
    let skipped = [Fallback {
        clip: voice.id.0.clone(),
        reason: "effects".to_owned(),
    }];
    let mut sources = decoded(&plain);
    sources[2].file = None;
    assert_eq!(voices(&plain, &sources, &skipped).len(), 1);
    Ok(())
}

/// Un instant se compte à l'échantillon le plus proche.
#[test]
fn an_instant_counts_to_the_nearest_sample() -> TestResult {
    assert_eq!(samples(at(1, 25)?), Some(1_920));
    assert_eq!(samples(at(1001, 30_000)?), Some(1_602));
    assert_eq!(samples(at(-1, 1)?), Some(-48_000));
    Ok(())
}
