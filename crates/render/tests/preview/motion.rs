//! L'aperçu d'un instant au milieu d'une animation (SV-422) : le moniteur
//! passe par le même compilateur que l'export, mais sur la seule fenêtre
//! du segment (`compile/single.rs`) ; les images clés s'y lisent à
//! l'instant du clip, pas à celui de la fenêtre.

use std::num::NonZeroU32;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfprobeProber, Frame, MediaIndex};
use svarog_render::FrameScale;
use svarog_timeline::{
    Animated, Clip, Ease, FrameRate, IdGen, Keyframe, Keys, Level, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, Transform,
};

use super::common::run;
use super::lab::{Lab, StdError, TestResult, at, request};

/// Du blanc sur V1, de 1 s à 3 s, son opacité de 0 à 100 % entre 0 et 2 s
/// du clip.
fn fading_in(lab: &Lab) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let file = lab.dir.join("white.mkv");
    let mut command = Command::new(lab.binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "color=c=white:size=320x240:rate=25"]);
    command.args(["-t", "3", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "média blanc")?;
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
    let key = |at, value| -> Result<Keyframe<0, 100>, Box<dyn StdError>> {
        Ok(Keyframe {
            at,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    clip.transform = Transform {
        opacity: Animated::Keyed {
            keys: Keys::new(vec![
                key(Timecode::ZERO, 0)?,
                key(Timecode::new(2, 1)?, 100)?,
            ])?,
        },
        ..Transform::IDENTITY
    };
    timeline.add_clip(video, clip)?;
    Ok((timeline, index))
}

/// La luminance approchée du pixel `(x, y)` d'une trame RGBA.
fn light(frame: &Frame, (x, y): (u32, u32)) -> Result<u16, Box<dyn StdError>> {
    let start = usize::try_from((y * frame.width + x) * 4)?;
    let pixel = frame.data.get(start..start + 3).ok_or("pixel hors trame")?;
    Ok(pixel.iter().map(|channel| u16::from(*channel)).sum::<u16>() / 3)
}

/// Tue : une opacité lue à l'instant de la fenêtre de l'aperçu plutôt
/// qu'à celui du clip, qui montrerait le début de la rampe partout.
#[test]
fn the_preview_mid_animation_shows_the_interpolated_opacity() -> TestResult {
    let Some(lab) = Lab::open("images-cles")? else {
        return Ok(());
    };
    let (timeline, index) = fading_in(&lab)?;
    let on = (&timeline, &index);
    // 2 s sur la timeline : 1 s dans le clip, la moitié de la rampe.
    let half = light(
        lab.frame(request(on, at(50)?, FrameScale::Full))?.as_ref(),
        (160, 120),
    )?;
    assert!((110..=145).contains(&half), "à mi-rampe : {half}");
    let start = light(
        lab.frame(request(on, at(25)?, FrameScale::Full))?.as_ref(),
        (160, 120),
    )?;
    assert!(start < 20, "au début du clip : {start}");
    Ok(())
}
