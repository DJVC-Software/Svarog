//! Les préréglages des réseaux (SV-445), rendus par un vrai ffmpeg et
//! sondés : le cadre, le codec, la cadence du projet, l'audio à 48 kHz et
//! l'atome `moov` devant `mdat` ; puis un projet horizontal mis en bandes
//! dans le cadre vertical, sans déformation.

// Les mesures se lisent dans le journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex, ProxyPolicy};
use svarog_render::{FfmpegRenderer, Fit, Launch, OutputPreset, RenderJob, RenderOutput, Renderer};
use svarog_timeline::{
    Clip, FrameRate, IdGen, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::run;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un plan de deux secondes à 24 i/s en `size`, avec un sinus, écrit et
/// sondé dans `dir`, et le montage qui le pose seul.
fn montage(
    binaries: &FfmpegBinaries,
    dir: &Path,
    size: (u32, u32),
) -> Result<(Arc<Timeline>, Arc<MediaIndex>), Box<dyn StdError>> {
    let shot = dir.join(format!("plan-{}x{}.mkv", size.0, size.1));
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
    command.arg(format!("testsrc2=size={}x{}:rate=24", size.0, size.1));
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100"]);
    command.args(["-t", "2", "-c:v", "libx264", "-preset", "ultrafast"]);
    command
        .args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"])
        .arg(&shot);
    run(command, "plan")?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let id = index.import(&prober, &mut ids, &shot)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let rate = FrameRate::new(24, 1)?;
    let mut timeline = Timeline::new(TimelineSettings::new(base, rate, size)?);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let two = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?;
    let media = index.media_ref(id).ok_or("plan absent")?;
    let clip = Clip::new(timeline.fresh()?, &media, two, Timecode::new(0, 1)?)?;
    timeline.add_clip(track, clip)?;
    Ok((Arc::new(timeline), Arc::new(index)))
}

/// Rend `montage` sous `preset` et `fit` dans `path`.
fn render(
    binaries: &FfmpegBinaries,
    montage: &(Arc<Timeline>, Arc<MediaIndex>),
    (preset, fit): (OutputPreset, Fit),
    path: PathBuf,
) -> TestResult {
    let output = RenderOutput {
        path,
        preset,
        prefer_hardware: false,
        subtitles: None,
        fit,
    };
    let job = RenderJob::new(Arc::clone(&montage.0), Arc::clone(&montage.1), output, None)?;
    let runtime = common::runtime()?;
    let sink = Arc::new(common::Recorder::watching());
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

/// Ce que ffprobe dit des flux de `file`, une ligne par flux :
/// `codec,largeur,hauteur,sar,cadence` pour l'image, `codec,fréquence,0/0`
/// pour le son, dans l'ordre où ffprobe les écrit.
fn streams(binaries: &FfmpegBinaries, file: &Path) -> Result<String, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args(["-v", "error", "-show_entries"]);
    command.args([
        "stream=codec_name,width,height,r_frame_rate,sample_aspect_ratio,sample_rate",
        "-of",
        "csv=p=0",
    ]);
    let probed = command.arg(file).stdin(Stdio::null()).output()?;
    if !probed.status.success() {
        return Err(format!("ffprobe : {}", String::from_utf8_lossy(&probed.stderr)).into());
    }
    // ffprobe finit ses lignes en `\r\n` sous Windows (SV-520) : la forme
    // comparée ne garde que les lignes.
    let text = String::from_utf8(probed.stdout)?;
    Ok(text.trim().lines().collect::<Vec<_>>().join("\n"))
}

/// Les types des atomes de premier niveau de `file`, dans l'ordre.
fn atoms(file: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let bytes = fs::read(file)?;
    let mut found = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let size: [u8; 4] = bytes[at..at + 4].try_into()?;
        found.push(String::from_utf8_lossy(&bytes[at + 4..at + 8]).into_owned());
        let size = usize::try_from(u32::from_be_bytes(size))?;
        if size < 8 {
            break;
        }
        at += size;
    }
    Ok(found)
}

/// `moov` avant `mdat`, comme Instagram l'exige.
fn moov_first(file: &Path) -> Result<bool, Box<dyn StdError>> {
    let atoms = atoms(file)?;
    let place = |name: &str| atoms.iter().position(|atom| atom == name);
    Ok(matches!((place("moov"), place("mdat")), (Some(moov), Some(mdat)) if moov < mdat))
}

#[test]
fn each_network_preset_writes_its_frame_h264_aac_48k_the_project_rate_and_moov_first() -> TestResult
{
    let Some(binaries) = common::ffmpeg("préréglages des réseaux")? else {
        return Ok(());
    };
    let dir = common::temp_dir("reseaux")?;
    let vertical = montage(&binaries, &dir, (1080, 1920))?;
    let square = montage(&binaries, &dir, (1080, 1080))?;
    let cases = [
        (OutputPreset::TikTok, &vertical, "1080,1920"),
        (OutputPreset::Reels, &vertical, "1080,1920"),
        (OutputPreset::Shorts, &vertical, "1080,1920"),
        (OutputPreset::Square1080, &square, "1080,1080"),
    ];
    for (preset, montage, frame) in cases {
        let file = dir.join(format!("{preset:?}.mp4"));
        render(
            &binaries,
            montage,
            (preset.clone(), Fit::Exact),
            file.clone(),
        )?;
        let probed = streams(&binaries, &file)?;
        let bytes = fs::metadata(&file)?.len();
        eprintln!(
            "{preset:?} : {bytes} octets ; {probed:?} ; atomes {:?}",
            atoms(&file)?
        );
        assert_eq!(
            probed,
            format!("h264,{frame},1:1,24/1\naac,48000,0/0"),
            "{preset:?}"
        );
        assert!(moov_first(&file)?, "{preset:?} : {:?}", atoms(&file)?);
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Un projet 1920 × 1080 exporté pour `TikTok` avec des bandes : le
/// fichier est en 1080 × 1920 à pixels carrés, noir au-dessus et
/// au-dessous de l'image, et l'image entière au milieu, ramenée à
/// 1080 × 608.
#[test]
fn a_landscape_project_letterboxed_for_tiktok_is_vertical_black_above_and_whole_inside()
-> TestResult {
    let Some(binaries) = common::ffmpeg("bandes")? else {
        return Ok(());
    };
    let dir = common::temp_dir("bandes")?;
    let landscape = montage(&binaries, &dir, (1920, 1080))?;
    let file = dir.join("bandes.mp4");
    render(
        &binaries,
        &landscape,
        (OutputPreset::TikTok, Fit::Letterbox),
        file.clone(),
    )?;
    let probed = streams(&binaries, &file)?;
    eprintln!("bandes : {probed:?}");
    assert!(probed.starts_with("h264,1080,1920,1:1,24/1"), "{probed}");
    // Le haut et le bas : du noir, à l'arrondi de l'encodeur près.
    for y in [100, 1820] {
        let [red, green, blue] = common::probe::pixel(&binaries, &file, 12, (540, y))?;
        assert!(
            red < 24 && green < 24 && blue < 24,
            "y = {y} : {red} {green} {blue}"
        );
    }
    // Le milieu : la mire, qui n'est noire nulle part sur toute une ligne.
    let lit = (0..1080)
        .step_by(60)
        .map(|x| common::probe::pixel(&binaries, &file, 12, (x, 960)))
        .collect::<Result<Vec<_>, _>>()?;
    assert!(lit.iter().any(|[r, g, b]| r.max(g).max(b) > &64), "{lit:?}");
    fs::remove_dir_all(&dir)?;
    Ok(())
}
