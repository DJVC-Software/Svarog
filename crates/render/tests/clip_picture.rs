//! Les effets de l'image d'un clip (SV-446), rendus par un vrai ffmpeg et
//! lus au pixel.
//!
//! Une mire `testsrc2` de 320 × 240 remplit le cadre : ses aplats et ses
//! contours donnent à la luminance une variance que le flou doit faire
//! baisser et la netteté monter. Une LUT identité, écrite par le test,
//! ne doit changer aucun pixel d'une source RGB : la trame est comparée
//! à celle du même clip sans LUT, empreinte contre empreinte.

// Un rendu non joué, et les mesures, se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Animated, Clip, FrameRate, IdGen, Level, Lut, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind, VideoEffects,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;

/// Écrit deux secondes de mire dans `dir`, en RGB sans perte.
fn chart(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("mire.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
    ]);
    command.args(["-i", "testsrc2=size=320x240:rate=25"]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "gbrp"]);
    command.arg(&file);
    run(command, "mire")?;
    Ok(file)
}

/// Écrit dans `dir` une LUT identité de côté 17.
fn identity_lut(dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let side = 17;
    let mut text = format!("TITLE \"identité\"\nLUT_3D_SIZE {side}\n");
    for b in 0..side {
        for g in 0..side {
            for r in 0..side {
                let at = |v: i32| f64::from(v) / f64::from(side - 1);
                writeln!(text, "{:.6} {:.6} {:.6}", at(r), at(g), at(b))?;
            }
        }
    }
    let file = dir.join("identite.cube");
    fs::write(&file, text)?;
    Ok(file)
}

/// Le rendu sans perte d'une seconde de mire passée par `effects`, et
/// les binaires qui l'ont fait ; `None` sans ffmpeg.
fn rendered(
    name: &str,
    effects: impl FnOnce(&Path) -> Result<VideoEffects, Box<dyn StdError>>,
) -> Result<Option<(FfmpegBinaries, PathBuf)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-picture-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &chart(&binaries, &dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.video_effects = effects(&dir)?;
    timeline.add_clip(video, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let file = common::render_lossless(&binaries, &graph, &dir, name)?;
    Ok(Some((binaries, file)))
}

/// La variance de la luminance de la trame `FRAME` de `file`.
fn variance(binaries: &FfmpegBinaries, file: &Path) -> Result<f64, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error"]);
    command.arg("-i").arg(file);
    command.args(["-vf", &format!("select=eq(n\\,{FRAME}),format=gray")]);
    command.args([
        "-frames:v",
        "1",
        "-fps_mode",
        "passthrough",
        "-f",
        "rawvideo",
        "-",
    ]);
    let read = command.stdin(Stdio::null()).output()?;
    if !read.status.success() || read.stdout.is_empty() {
        return Err(format!("trame : {}", String::from_utf8_lossy(&read.stderr)).into());
    }
    let count = f64::from(u32::try_from(read.stdout.len())?);
    let mean = read.stdout.iter().map(|&v| f64::from(v)).sum::<f64>() / count;
    let spread = read
        .stdout
        .iter()
        .map(|&v| (f64::from(v) - mean).powi(2))
        .sum::<f64>();
    Ok(spread / count)
}

/// La variance de la mire sous `effects`, `None` sans ffmpeg.
fn measured(name: &str, effects: VideoEffects) -> Result<Option<f64>, Box<dyn StdError>> {
    let Some((binaries, file)) = rendered(name, |_| Ok(effects))? else {
        return Ok(None);
    };
    let measured = variance(&binaries, &file)?;
    eprintln!("{name} : variance {measured:.1}");
    Ok(Some(measured))
}

/// Une force fixe.
fn amount(value: i32) -> Result<Animated<0, 100>, Box<dyn StdError>> {
    Ok(Animated::Fixed(Level::new(value)?))
}

/// Tue : le flou oublié, ou sa force lue à l'envers.
#[test]
fn a_blur_lowers_the_variance_of_a_chart() -> TestResult {
    let Some(plain) = measured("plain-blur", VideoEffects::NEUTRAL)? else {
        return Ok(());
    };
    let blurred = VideoEffects {
        blur: amount(60)?,
        ..VideoEffects::NEUTRAL
    };
    let Some(blurred) = measured("blur", blurred)? else {
        return Ok(());
    };
    assert!(blurred < plain * 0.95, "{blurred} contre {plain}");
    Ok(())
}

/// Tue : la netteté oubliée, ou posée comme un flou.
#[test]
fn sharpening_raises_the_variance_of_a_chart() -> TestResult {
    let Some(plain) = measured("plain-sharpen", VideoEffects::NEUTRAL)? else {
        return Ok(());
    };
    let sharpened = VideoEffects {
        sharpen: amount(100)?,
        ..VideoEffects::NEUTRAL
    };
    let Some(sharpened) = measured("sharpen", sharpened)? else {
        return Ok(());
    };
    assert!(sharpened > plain * 1.02, "{sharpened} contre {plain}");
    Ok(())
}

/// Tue : une LUT lue de travers, une interpolation qui déplace les
/// valeurs, ou un passage de format que le clip sans LUT ne fait pas.
#[test]
fn an_identity_lut_changes_no_pixel() -> TestResult {
    let Some((binaries, plain)) = rendered("plain-lut", |_| Ok(VideoEffects::NEUTRAL))? else {
        return Ok(());
    };
    let looked = |dir: &Path| -> Result<VideoEffects, Box<dyn StdError>> {
        let path = identity_lut(dir)?.to_str().ok_or("chemin")?.to_owned();
        Ok(VideoEffects {
            lut: Some(Lut::full(path)),
            ..VideoEffects::NEUTRAL
        })
    };
    let Some((_, looked)) = rendered("lut", looked)? else {
        return Ok(());
    };
    let plain = common::probe::frame_hashes(&binaries, &plain, None)?;
    let looked = common::probe::frame_hashes(&binaries, &looked, None)?;
    assert_eq!(looked.len(), 25, "une seconde à 25 i/s");
    assert_eq!(looked, plain);
    Ok(())
}

/// Une force qui monte de 0 à `top` sur la seconde du clip.
fn rising(top: i32) -> Result<Animated<0, 100>, Box<dyn StdError>> {
    let key = |at, value| -> Result<svarog_timeline::Keyframe<0, 100>, Box<dyn StdError>> {
        Ok(svarog_timeline::Keyframe {
            at: Timecode::new(at, 1)?,
            value: Level::new(value)?,
            ease: svarog_timeline::Ease::Linear,
        })
    };
    Ok(Animated::Keyed {
        keys: svarog_timeline::Keys::new(vec![key(0, 0)?, key(1, top)?])?,
    })
}

/// Tue : un filtre ou une expression que ffmpeg refuse, ou une courbe
/// qui ne bouge pas : la première trame, à force nulle, est celle du clip
/// sans effet, la dernière ne l'est plus.
#[test]
fn every_effect_animated_starts_untouched_and_ends_changed() -> TestResult {
    let Some((binaries, plain)) = rendered("plain-all", |_| Ok(VideoEffects::NEUTRAL))? else {
        return Ok(());
    };
    let animated = |dir: &Path| -> Result<VideoEffects, Box<dyn StdError>> {
        let path = identity_lut(dir)?.to_str().ok_or("chemin")?.to_owned();
        Ok(VideoEffects {
            blur: rising(40)?,
            sharpen: rising(40)?,
            vignette: rising(80)?,
            grain: rising(60)?,
            monochrome: rising(100)?,
            lut: Some(Lut {
                path,
                strength: rising(100)?,
            }),
            ..VideoEffects::NEUTRAL
        })
    };
    let Some((_, all)) = rendered("all", animated)? else {
        return Ok(());
    };
    let plain = common::probe::frame_hashes(&binaries, &plain, None)?;
    let all = common::probe::frame_hashes(&binaries, &all, None)?;
    assert_eq!(all.len(), 25);
    assert_eq!(all.first(), plain.first(), "à force nulle, rien");
    assert_ne!(all.last(), plain.last(), "à la fin, tout");
    Ok(())
}
