//! Le master à l'export (SV-475), rendu par un vrai ffmpeg et mesuré
//! après rendu : une épreuve trop forte et une trop faible, toutes deux
//! amenées à −14 LUFS à ±0,5 LU, leurs crêtes vraies sous −1 dBTP.
//!
//! L'épreuve trop faible porte des salves quinze fois plus fortes que son
//! fond : amenée à la cible, elle dépasserait la pleine échelle, et c'est
//! le limiteur qui les tient.

// Les mesures avant et après se disent au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfmpegLoudnessMeter, FfprobeProber, MediaIndex, ProxyPolicy};
use svarog_render::{FfmpegRenderer, Launch, OutputPreset, RenderJob, RenderOutput, Renderer};
use svarog_timeline::{
    Clip, FrameRate, IdGen, Master, MixLevels, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

mod common;

use common::{Recorder, run};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un sinus de 440 Hz à 0,9 de la pleine échelle, modulé : vers −8 LUFS.
const LOUD: &str = "0.9*sin(2*PI*440*t)*(0.6+0.4*sin(2*PI*3*t))";

/// Un sinus à 0,03, et chaque seconde une salve de 50 ms à 0,4 en cloche :
/// vers −27 LUFS. Les virgules s'échappent : elles séparent les filtres.
const QUIET: &str = "0.03*sin(2*PI*440*t)\
    +0.4*lt(mod(t\\,1)\\,0.05)*pow(sin(PI*mod(t\\,1)/0.05)\\,2)*sin(2*PI*1000*t)";

/// Le plan de six secondes dont le son suit `expression`, écrit dans
/// `dir`, et le montage qui le pose sous le master −14 LUFS, −1 dBTP.
fn montage(
    binaries: &FfmpegBinaries,
    dir: &Path,
    expression: &str,
) -> Result<(Timeline, MediaIndex, PathBuf), Box<dyn StdError>> {
    let shot = dir.join("plan.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "color=c=gray:size=160x120:rate=25"]);
    let sound = format!("aevalsrc={expression}:s=48000:c=stereo");
    command.args(["-f", "lavfi", "-i", &sound]);
    command.args(["-t", "6", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "pcm_f32le"]);
    command.arg(&shot);
    run(command, "plan")?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let id = index.import(&prober, &mut ids, &shot)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (160, 120))?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let six = TimeRange::new(Timecode::ZERO, Timecode::new(6, 1)?)?;
    let media = index.media_ref(id).ok_or("plan absent")?;
    let clip = Clip::new(timeline.fresh()?, &media, six, Timecode::ZERO)?;
    timeline.add_clip(track, clip)?;
    timeline.set_master(Master::new(Some(-140), Some(-10))?);
    Ok((timeline, index, shot))
}

/// Exporte `timeline` dans `path`, en AAC comme pour `YouTube`.
fn export(
    binaries: &FfmpegBinaries,
    timeline: Timeline,
    index: MediaIndex,
    path: &Path,
) -> TestResult {
    let output = RenderOutput {
        path: path.to_path_buf(),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: svarog_render::Fit::Exact,
    };
    let job = RenderJob::new(Arc::new(timeline), Arc::new(index), output, None)?;
    let sink = Arc::new(Recorder::watching());
    let launch = Launch {
        id: common::render_id(1)?,
        job,
        sink: Arc::clone(&sink) as _,
        cancel: Arc::new(sink.stop()),
    };
    let runtime = common::runtime()?;
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    ));
    renderer.start(launch)?.wait()?;
    Ok(())
}

/// La sonie et la crête vraie de `file`, mesurées par `ebur128`.
fn measured(binaries: &FfmpegBinaries, file: &Path) -> Result<MixLevels, Box<dyn StdError>> {
    let meter = FfmpegLoudnessMeter::new(binaries.ffmpeg().to_path_buf(), Duration::from_secs(60));
    Ok(meter.measure_mix(file)?)
}

/// L'épreuve `expression` exportée sous le master : la sonie et la crête
/// avant, puis après, en dixièmes.
fn mastered(test: &str, expression: &str) -> Result<Option<[i32; 4]>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let dir = common::temp_dir(test)?;
    let (timeline, index, shot) = montage(&binaries, &dir, expression)?;
    let before = measured(&binaries, &shot)?;
    let out = dir.join("export.mp4");
    export(&binaries, timeline, index, &out)?;
    let after = measured(&binaries, &out)?;
    std::fs::remove_dir_all(&dir)?;
    let peak = |levels: &MixLevels| levels.true_peak().unwrap_or(i32::MIN);
    let read = [
        before.integrated,
        peak(&before),
        after.integrated,
        peak(&after),
    ];
    eprintln!(
        "{test} : avant {} LUFS {} dBTP, après {} LUFS {} dBTP (dixièmes)",
        read[0], read[1], read[2], read[3]
    );
    Ok(Some(read))
}

#[test]
fn a_too_loud_mix_comes_down_to_the_target_under_the_ceiling() -> TestResult {
    let Some([before, _, after, peak]) = mastered("master-fort", LOUD)? else {
        return Ok(());
    };
    assert!(before > -110, "l'épreuve n'est pas trop forte : {before}");
    assert!((after + 140).abs() <= 5, "sonie après master : {after}");
    assert!(peak <= -10, "crête vraie après master : {peak}");
    Ok(())
}

#[test]
fn a_too_quiet_mix_with_crests_comes_up_to_the_target_under_the_ceiling() -> TestResult {
    let Some([before, _, after, peak]) = mastered("master-faible", QUIET)? else {
        return Ok(());
    };
    assert!(before < -200, "l'épreuve n'est pas trop faible : {before}");
    assert!((after + 140).abs() <= 5, "sonie après master : {after}");
    assert!(peak <= -10, "crête vraie après master : {peak}");
    Ok(())
}
