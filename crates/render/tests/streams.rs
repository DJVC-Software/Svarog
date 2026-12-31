//! L'image seule et le son seul (SV-412), rendus par un vrai ffmpeg et
//! sondés.
//!
//! Un clip de deux secondes dont le son est un sinus, sur la piste vidéo,
//! et une image fixe sans son sur une seconde piste vidéo : l'image seule
//! ouvre les deux fichiers, le son seul n'ouvre que celui qui sonne.

// Un rendu non joué se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex, Prober, ProxyPolicy, Stream};
use svarog_render::{
    FfmpegRenderer, Launch, OutputPreset, RenderJob, RenderOutput, Renderer, Streams,
};
use svarog_timeline::{
    Clip, FrameRate, IdGen, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};
use tokio::runtime::Runtime;

mod common;

use common::{Recorder, run};

type TestResult = Result<(), Box<dyn StdError>>;

/// `num / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Le plan qui sonne et le logo muet, écrits et sondés dans `dir`, et le
/// montage qui les pose.
fn montage(
    binaries: &FfmpegBinaries,
    dir: &Path,
) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let (shot, logo) = (dir.join("plan.mkv"), dir.join("logo.png"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    command.arg(&shot);
    run(command, "plan")?;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args([
        "-f",
        "lavfi",
        "-i",
        "color=c=red:size=64x64",
        "-frames:v",
        "1",
    ]);
    command.arg(&logo);
    run(command, "logo")?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let shot = index.import(&prober, &mut ids, &shot)?;
    let logo = index.import(&prober, &mut ids, &logo)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let two = TimeRange::new(at(0, 1)?, at(2, 1)?)?;
    let media = index.media_ref(shot).ok_or("plan absent")?;
    let clip = Clip::new(timeline.fresh()?, &media, two, at(0, 1)?)?;
    timeline.add_clip(below, clip)?;
    let media = index.media_ref(logo).ok_or("logo absent")?;
    let one = TimeRange::new(at(0, 1)?, at(1, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, one, at(0, 1)?)?;
    timeline.add_clip(above, clip)?;
    Ok((timeline, index))
}

/// Rend `streams` de `montage` dans `path`.
fn render(
    runtime: &Runtime,
    binaries: &FfmpegBinaries,
    montage: (&Arc<Timeline>, &Arc<MediaIndex>),
    (streams, path): (Streams, PathBuf),
) -> TestResult {
    let output = RenderOutput {
        path,
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: svarog_render::Fit::Exact,
    };
    let job = RenderJob::new(Arc::clone(montage.0), Arc::clone(montage.1), output, None)?
        .with_streams(streams);
    let sink = Arc::new(Recorder::watching());
    let launch = Launch {
        id: common::render_id(1)?,
        job,
        sink: Arc::clone(&sink) as _,
        cancel: Arc::new(sink.stop()),
    };
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    ));
    renderer.start(launch)?.wait()?;
    Ok(())
}

/// Les genres des flux de `file`, dans l'ordre : `v` ou `a`.
fn kinds(binaries: &FfmpegBinaries, file: &Path) -> Result<String, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    Ok(prober
        .probe(file)?
        .streams
        .iter()
        .map(|stream| match stream {
            Stream::Video { .. } => 'v',
            Stream::Audio { .. } => 'a',
            Stream::Subtitle { .. } => 's',
        })
        .collect())
}

/// Rend dans `dir` l'image seule, puis le son seul : les deux fichiers,
/// dans cet ordre.
fn rendered_apart(
    binaries: &FfmpegBinaries,
    dir: &Path,
) -> Result<[PathBuf; 2], Box<dyn StdError>> {
    let (timeline, index) = montage(binaries, dir)?;
    let montage = (&Arc::new(timeline), &Arc::new(index));
    let runtime = common::runtime()?;
    let files = [dir.join("image.mp4"), dir.join("son.mp4")];
    let [picture, sound] = &files;
    render(
        &runtime,
        binaries,
        montage,
        (Streams::Picture, picture.clone()),
    )?;
    render(&runtime, binaries, montage, (Streams::Sound, sound.clone()))?;
    Ok(files)
}

#[test]
fn picture_and_sound_render_apart() -> TestResult {
    let Some(binaries) = common::ffmpeg("image et son à part")? else {
        return Ok(());
    };
    let dir = common::temp_dir("flux")?;
    let [picture, sound] = rendered_apart(&binaries, &dir)?;
    assert_eq!(
        kinds(&binaries, &picture)?,
        "v",
        "l'image seule n'a pas de son"
    );
    assert_eq!(
        kinds(&binaries, &sound)?,
        "a",
        "le son seul n'a pas d'image"
    );
    let two = at(2, 1)?;
    common::probe::check_duration(&binaries, &picture, two)?;
    let heard = common::probe::audio_duration(&binaries, &sound)?;
    let gap = heard.checked_sub(two)?;
    assert!(
        at(-1, 25)? <= gap && gap <= at(1, 25)?,
        "son de {heard:?}, attendu {two:?} à une trame près"
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
