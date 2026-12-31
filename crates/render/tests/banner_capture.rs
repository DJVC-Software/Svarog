//! L'image du bandeau des épisodes exporté (SV-427) : un plan vertical
//! 1080 × 1920 de deux secondes, un gros titre jaune contouré de noir qui
//! entre en pop, et un bandeau — texte noir de 80 sur un fond jaune aux
//! coins de 28, contour noir de 7, marge de 40 — qui monte en place ;
//! rendus par le compilateur et ffmpeg comme un export. Les trames de
//! 0,04 s (le pop encore gros) et d'1 s (en place) sont extraites par
//! ffmpeg dans `target/captures/bandeau-pop.png` et `bandeau.png`. Un
//! outil : l'image se regarde, elle ne se juge pas ; les critères mesurés
//! sont `text_motion.rs` et `text_box.rs`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Align, Anchor, Animation, AnimationKind, Clip, Finish, FrameRate, IdGen, Outline, Ratio, Rgba,
    TextLayer, TextStyle, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{assets, render_lossless, run, temp_dir};

const SIZE: (u32, u32) = (1080, 1920);
const FAMILY: &str = "Liberation Sans";
const YELLOW: Rgba = Rgba {
    r: 0xff,
    g: 0xd4,
    b: 0,
    a: 0xff,
};
const BLACK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0xff,
};

#[test]
#[ignore = "un outil, lancé à la main : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_episode_banner_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg("the_episode_banner_is_written_as_a_picture")? else {
        return Ok(());
    };
    let fonts = FontIndex::detect();
    let dir = temp_dir("bandeau-capture")?;
    let media = dir.join("plan.mp4");
    footage(&binaries, &media)?;
    let (timeline, index) = timeline(&binaries, &media)?;
    let graph = compile(&timeline, assets(&index, &fonts), None, None)?;
    let rendered = render_lossless(&binaries, &graph, &dir, "bandeau")?;
    for (at, name) in [("0.04", "bandeau-pop.png"), ("1", "bandeau.png")] {
        let picture = captures()?.join(name);
        let mut command = Command::new(binaries.ffmpeg());
        command.args([
            "-hide_banner",
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-ss",
            at,
            "-i",
        ]);
        command.arg(&rendered);
        command.args(["-frames:v", "1"]);
        command.arg(&picture);
        run(command, "extraction de la trame")?;
        eprintln!("écrit : {}", picture.display());
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Le gros titre : jaune, gras, contour noir de 11, 150 pixels, en pop.
fn headline() -> Result<(TextStyle, Animation), Box<dyn StdError>> {
    let style = TextStyle {
        font_family: FAMILY.to_owned(),
        size_px: 150,
        color: YELLOW,
        outline: Some(Outline {
            color: BLACK,
            width_px: 11,
        }),
        background: None,
        align: Align::Center,
        finish: Finish {
            bold: true,
            ..Finish::default()
        },
    };
    let pop = Animation::new(AnimationKind::Pop, Animation::usual(AnimationKind::Pop))?;
    Ok((style, pop))
}

/// Le bandeau : noir de 80 sur jaune, coins de 28, contour noir de 7,
/// marge de 40, qui monte en place en 0,4 s.
fn banner() -> Result<(TextStyle, Animation), Box<dyn StdError>> {
    let style = TextStyle {
        font_family: FAMILY.to_owned(),
        size_px: 80,
        color: BLACK,
        outline: None,
        background: Some(YELLOW),
        align: Align::Center,
        finish: Finish {
            bold: true,
            box_padding_px: 40,
            box_radius_px: 28,
            box_outline: Some(Outline {
                color: BLACK,
                width_px: 7,
            }),
            ..Finish::default()
        },
    };
    let slide = Animation::new(AnimationKind::SlideUp, Timecode::new(2, 5)?)?;
    Ok((style, slide))
}

/// Deux secondes d'un dégradé vertical qui bouge, avec du silence.
fn footage(binaries: &FfmpegBinaries, path: &Path) -> Result<(), Box<dyn StdError>> {
    let (width, height) = SIZE;
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
    ]);
    command.arg(format!("gradients=s={width}x{height}:r=25:speed=0.02:n=3"));
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", "2"]);
    command.args([
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
    ]);
    command.args(["-c:a", "aac"]);
    command.arg(path);
    run(command, "plan vertical")
}

/// Le plan sur une piste vidéo, le titre et le bandeau sur une piste
/// Titres, et l'index qui connaît le plan.
fn timeline(
    binaries: &FfmpegBinaries,
    media: &Path,
) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), media)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, SIZE)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(id).ok_or("média absent")?;
    let whole = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &reference, whole, Timecode::new(0, 1)?)?;
    timeline.add_clip(track, clip)?;
    for (rank, (text, (style, entrance), y)) in [
        ("ÇA PART !", headline()?, Ratio::new(22, 100)?),
        ("Épisode 3 — le bandeau", banner()?, Ratio::new(1, 2)?),
    ]
    .into_iter()
    .enumerate()
    {
        let titles = timeline.add_track(TrackKind::Text, format!("Titres {rank}"))?;
        let mut layer = TextLayer::new(timeline.fresh()?, whole, text, style)?;
        layer.anchor = Anchor::Center;
        layer.set_position(Ratio::HALF, y)?;
        layer.motion.entrance = Some(entrance);
        timeline.add_layer(titles, layer)?;
    }
    Ok((timeline, index))
}

/// `target/captures`, créé s'il manque.
fn captures() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
