//! L'aperçu d'un instant au pic d'un punch (SV-431) : le moniteur passe
//! par le même compilateur que l'export, sur la seule fenêtre du segment
//! (`compile/single.rs`) ; le punch s'y lit à l'instant de la piste, pas à
//! celui de la fenêtre.

use std::num::NonZeroU32;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfprobeProber, Frame, MediaIndex};
use svarog_render::FrameScale;
use svarog_timeline::{
    Clip, FrameRate, IdGen, Level, Motion, Punch, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

use super::common::run;
use super::lab::{Lab, StdError, TestResult, at, request};

/// Un carré noir de 100 px au centre d'un fond blanc, posé à 1 s, un
/// punch de 14 % à 6/5 s (trame 30).
fn punched(lab: &Lab) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let file = lab.dir.join("carre.mkv");
    let mut command = Command::new(lab.binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
    ]);
    command.args([
        "-i",
        "color=c=white:size=320x240:rate=25,drawbox=x=110:y=70:w=100:h=100:color=black:t=fill",
    ]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "carré noir")?;
    let prober = FfprobeProber::new(
        lab.binaries.ffprobe().to_path_buf(),
        Duration::from_secs(30),
    );
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &file)?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(1, 1)?)?;
    clip.motion = Motion {
        punch: vec![Punch {
            at: Timecode::new(6, 5)?,
            strength: Level::new(14)?,
        }],
        ..Motion::STILL
    };
    timeline.add_clip(video, clip)?;
    Ok((timeline, index))
}

/// La largeur du carré sur la ligne du milieu d'une trame RGBA.
fn width(frame: &Frame) -> Result<usize, Box<dyn StdError>> {
    let start = usize::try_from(frame.width * 120 * 4)?;
    let end = start + usize::try_from(frame.width * 4)?;
    let row = frame.data.get(start..end).ok_or("ligne hors trame")?;
    let (pixels, _) = row.as_chunks::<4>();
    Ok(pixels
        .iter()
        .filter(|[r, g, b, _]| u16::from(*r) + u16::from(*g) + u16::from(*b) < 384)
        .count())
}

/// Tue : un punch lu au temps de la fenêtre de l'aperçu, qui frapperait
/// au début de chaque segment, ou absent du moniteur.
#[test]
fn the_preview_at_a_punch_peak_shows_the_grown_image() -> TestResult {
    let Some(lab) = Lab::open("camera")? else {
        return Ok(());
    };
    let (timeline, index) = punched(&lab)?;
    let on = (&timeline, &index);
    let before = width(lab.frame(request(on, at(29)?, FrameScale::Full))?.as_ref())?;
    let peak = width(lab.frame(request(on, at(30)?, FrameScale::Full))?.as_ref())?;
    assert!(before.abs_diff(100) <= 1, "avant : {before}");
    assert!(peak.abs_diff(114) <= 2, "au pic : {peak}");
    Ok(())
}
