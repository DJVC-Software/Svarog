//! Ce que les épreuves du lecteur partagent : `ffmpeg` pour leurs médias,
//! et une scène lue d'une timeline du domaine, comme la ressource du
//! projet la donne à la fenêtre.

use std::error::Error;
use std::num::NonZeroU32;
use std::process::{Command, Stdio};

use serde_json::json;
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, MediaRef, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind, Volume,
};

use crate::domain::{Current, Scene};

/// `ffmpeg` lancé avec `args`, jusqu'à sa fin ; faux s'il manque.
pub(super) fn ffmpeg(args: &[&str]) -> Result<bool, Box<dyn Error>> {
    let run = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .status();
    match run {
        Ok(status) if status.success() => Ok(true),
        Ok(status) => Err(format!("ffmpeg {args:?} : {status}").into()),
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() => {
            Err("ffmpeg manque, et SVAROG_REQUIRE_FFMPEG est posée".into())
        }
        Err(_) => Ok(false),
    }
}

/// La scène de `timeline`.
pub(crate) fn scene_of(timeline: &Timeline) -> Result<Scene, Box<dyn Error>> {
    let current: Current = serde_json::from_value(json!({ "timeline": timeline, "media": [] }))?;
    Ok(current.into())
}

/// Une timeline à 25 i/s sur une base de 48 kHz, vide.
pub(super) fn timeline() -> Result<Timeline, Box<dyn Error>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (160, 90))?;
    Ok(Timeline::new(settings))
}

/// La scène d'un seul clip son de `seconds` secondes, au début d'une
/// piste audio, et l'identifiant de son média, tel que la scène l'écrit.
pub(crate) fn one_clip(seconds: i64) -> Result<(Scene, String), Box<dyn Error>> {
    one_clip_at(seconds, 100)
}

/// La même, le clip au volume `percent`.
pub(super) fn one_clip_at(seconds: i64, percent: u16) -> Result<(Scene, String), Box<dyn Error>> {
    let mut timeline = timeline()?;
    let track = timeline.add_track(TrackKind::Audio, "son")?;
    let id: MediaId = IdGen::new().fresh()?;
    let media = MediaRef {
        id,
        duration: Timecode::new(seconds, 1)?,
        has_video: false,
        audio_channels: 2,
        frame_rate: None,
    };
    let whole = TimeRange::new(Timecode::ZERO, Timecode::new(seconds, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, whole, Timecode::ZERO)?;
    clip.volume = Volume::new(percent)?;
    timeline.add_clip(track, clip)?;
    let scene = scene_of(&timeline)?;
    let media = scene.lanes()[0].clips.items()[0]
        .media
        .clone()
        .ok_or("clip sans média")?;
    Ok((scene, media))
}
