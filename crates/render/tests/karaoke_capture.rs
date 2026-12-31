//! L'image d'un sous-titre karaoké exporté (SV-424) : un plan vertical
//! 1080 × 1920 de deux secondes, des sous-titres incrustés mot à mot sous
//! le style des épisodes — modèle « Épisode », Montserrat Black de 78,
//! capitales, mot dit jaune grossi de 13 % d'un saut, à 68 % de la hauteur —, rendus par le compilateur et ffmpeg comme un
//! export, puis la trame d'1,1 s extraite par ffmpeg dans
//! `target/captures/sous-titres-karaoke.png`. Un outil : l'image se
//! regarde, elle ne se juge pas ; le critère mesuré est `karaoke.rs`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{AssStyle, FontIndex, compile, srt_to_ass};
use svarog_timeline::{
    Clip, Entrance, FrameRate, GroupSize, IdGen, Karaoke, Rgba, TextPreset, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind, WordScale,
};

mod common;

use common::{assets, render_lossless, run, temp_dir};

const SIZE: (u32, u32) = (1080, 1920);

/// Six mots, un par réplique, comme une transcription au mot les donne.
const SRT: &str = "1\n00:00:00,100 --> 00:00:00,450\nOn,\n\n\
                   2\n00:00:00,450 --> 00:00:00,800\nmonte\n\n\
                   3\n00:00:00,800 --> 00:00:01,300\ntout\n\n\
                   4\n00:00:01,300 --> 00:00:01,500\nen\n\n\
                   5\n00:00:01,500 --> 00:00:01,750\nun\n\n\
                   6\n00:00:01,750 --> 00:00:02,000\ngeste.\n";

#[test]
#[ignore = "un outil, lancé à la main : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_karaoke_export_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg("the_karaoke_export_is_written_as_a_picture")? else {
        return Ok(());
    };
    let fonts = FontIndex::detect();
    let dir = temp_dir("karaoke-capture")?;
    let media = dir.join("plan.mp4");
    footage(&binaries, &media)?;
    let script = dir.join("sous-titres.ass");
    fs::write(&script, srt_to_ass(SRT, &style()?, SIZE)?)?;
    let timeline = timeline(&binaries, &media)?;
    let (timeline, index) = timeline;
    let graph = compile(&timeline, assets(&index, &fonts), None, Some(&script))?;
    let rendered = render_lossless(&binaries, &graph, &dir, "karaoke")?;
    let picture = captures()?.join("sous-titres-karaoke.png");
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-ss",
        "1.1",
        "-i",
    ]);
    command.arg(&rendered);
    command.args(["-frames:v", "1"]);
    command.arg(&picture);
    run(command, "extraction de la trame")?;
    let _ = fs::remove_dir_all(&dir);
    eprintln!("écrit : {}", picture.display());
    Ok(())
}

/// Le style des épisodes : trois mots par groupe, en capitales, le mot
/// dit jaune, grossi de 13 % d'un saut qui retombe ; la marge met le
/// milieu du texte à 68 % de la hauteur.
fn style() -> Result<AssStyle, Box<dyn StdError>> {
    Ok(AssStyle {
        positions: Vec::new(),
        font: "Montserrat Black".to_owned(),
        size: NonZeroU32::new(78).ok_or("taille nulle")?,
        margin: 575,
        preset: Some(TextPreset::Episode),
        karaoke: Some(Karaoke {
            words_per_group: GroupSize::new(3)?,
            accent: Rgba {
                r: 0xff,
                g: 0xd4,
                b: 0,
                a: 0xff,
            },
            scale_percent: WordScale::new(113)?,
            entrance: Entrance::Cut,
            uppercase: true,
            word_pop: true,
            max_width_percent: None,
        }),
    })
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

/// Le plan seul sur une piste vidéo, et l'index qui le connaît.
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
    Ok((timeline, index))
}

/// `target/captures`, créé s'il manque.
fn captures() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
