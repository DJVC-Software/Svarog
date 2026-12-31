//! Une suite d'images posée sur la timeline (SV-433) se rend comme la
//! même suite encodée : trame pour trame, par un vrai ffmpeg, à la
//! cadence de l'import.

// Un rendu non joué se dit au lecteur du journal de test.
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
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Quarante-huit images `testsrc` de 160 × 120 en `frames/00001.png…`,
/// et la même suite encodée sans perte, en PNG dans un Matroska : les
/// deux décodent les mêmes pixels.
fn sources(binaries: &FfmpegBinaries, dir: &Path) -> Result<(PathBuf, PathBuf), Box<dyn StdError>> {
    let frames = dir.join("frames");
    fs::create_dir_all(&frames)?;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args([
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=160x120:r=24",
        "-frames:v",
        "48",
    ]);
    command.arg(frames.join("%05d.png"));
    run(command, "images")?;
    let encoded = dir.join("encoded.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command
        .args(["-framerate", "24", "-i"])
        .arg(frames.join("%05d.png"));
    command.args(["-c:v", "png"]).arg(&encoded);
    run(command, "suite encodée")?;
    Ok((frames, encoded))
}

/// Une seconde du média `id`, prise à 0,5 s de sa source, seule sur V1
/// d'une timeline à 24 i/s.
fn rendered(
    binaries: &FfmpegBinaries,
    (index, id): (&MediaIndex, MediaId),
    dir: &Path,
    name: &str,
) -> Result<PathBuf, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_24, (160, 120))?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(id).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(1, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    timeline.add_clip(track, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(index, &fonts), None, None)?;
    graph.validate()?;
    common::render_lossless(binaries, &graph, dir, name)
}

/// Tue : une suite ouverte sans sa cadence (25 i/s, la seconde prise
/// ailleurs), ou depuis la mauvaise image.
#[test]
fn a_sequence_renders_frame_for_frame_like_the_same_images_encoded() -> TestResult {
    let Some(binaries) = common::ffmpeg("sequence-render")? else {
        return Ok(());
    };
    let dir = temp_dir("sequence-render")?;
    let (frames, encoded) = sources(&binaries, &dir)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let sequence = index.import_sequence(&prober, &mut ids, (&frames, FrameRate::FPS_24))?;
    let video = index.import(&prober, &mut ids, &encoded)?;
    let from_sequence = rendered(&binaries, (&index, sequence), &dir, "sequence")?;
    let from_video = rendered(&binaries, (&index, video), &dir, "video")?;
    let hashes = common::probe::frame_hashes(&binaries, &from_sequence, None)?;
    assert_eq!(hashes.len(), 24);
    assert_eq!(
        hashes,
        common::probe::frame_hashes(&binaries, &from_video, None)?
    );
    // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
