//! Le solo et le panoramique (SV-413), rendus par un vrai ffmpeg et
//! mesurés au décibel, canal par canal.
//!
//! Une vidéo de deux secondes dont le son est un sinus à 440 Hz, sur la
//! piste vidéo ; sur une piste audio, deux secondes de silence. Mettre le
//! silence en solo doit taire le sinus ; un panoramique à −100 du sinus
//! doit vider le canal droit et garder le gauche plein.

// Un rendu non joué se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, Pan, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le silence le plus haut qu'on admette d'un canal tu, en dB.
const SILENT: f64 = -60.0;

fn at(num: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, 1)?)
}

/// Écrit le média d'image et son sinus, et le silence, dans `dir`.
fn media(binaries: &FfmpegBinaries, dir: &Path) -> Result<(PathBuf, PathBuf), Box<dyn StdError>> {
    let (picture, hush) = (dir.join("picture.mkv"), dir.join("hush.wav"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    command.arg(&picture);
    run(command, "média d'image")?;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=mono"]);
    command.args(["-t", "3", "-c:a", "pcm_s16le"]);
    command.arg(&hush);
    run(command, "média muet")?;
    Ok((picture, hush))
}

/// Les deux médias écrits et sondés dans `dir`, et leurs identifiants.
fn imported(
    binaries: &FfmpegBinaries,
    dir: &Path,
) -> Result<(MediaIndex, (MediaId, MediaId)), Box<dyn StdError>> {
    let (picture, hush) = media(binaries, dir)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let picture = index.import(&prober, &mut ids, &picture)?;
    let hush = index.import(&prober, &mut ids, &hush)?;
    Ok((index, (picture, hush)))
}

/// Le montage : l'image et son sinus sur `[0, 2)` de la piste vidéo, le
/// silence sur `[0, 2)` d'une piste audio ; `tune` appliqué à la timeline.
fn timeline(
    index: &MediaIndex,
    (picture, hush): (MediaId, MediaId),
    tune: impl Fn(&mut Timeline) -> TestResult,
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let source = TimeRange::new(at(0)?, at(2)?)?;
    for (track, media) in [(video, picture), (audio, hush)] {
        let media = index.media_ref(media).ok_or("média absent")?;
        let clip = Clip::new(timeline.fresh()?, &media, source, at(0)?)?;
        timeline.add_clip(track, clip)?;
    }
    tune(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Le niveau moyen, en dB, du canal `channel` (0 gauche, 1 droit) du son
/// de `file`, sur `[0,5 s, 1,5 s)`.
fn level(binaries: &FfmpegBinaries, file: &Path, channel: u8) -> Result<f64, Box<dyn StdError>> {
    let filter = format!("pan=mono|c0=c{channel},atrim=start=0.5:end=1.5,volumedetect");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"]);
    command.arg(file);
    command.args(["-map", "0:a", "-af", &filter, "-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    let value = report
        .rsplit("mean_volume:")
        .next()
        .filter(|_| report.contains("mean_volume:"))
        .and_then(|level| level.split_whitespace().next())
        .ok_or_else(|| format!("volumedetect sans mesure :\n{report}"))?;
    Ok(value.parse()?)
}

/// Les niveaux gauche et droit du montage réglé par `tune`, puis ceux du
/// même montage sans réglage.
fn channels(
    binaries: &FfmpegBinaries,
    name: &str,
    tune: impl Fn(&mut Timeline) -> TestResult,
) -> Result<([f64; 2], [f64; 2]), Box<dyn StdError>> {
    let dir = temp_dir(&format!("mix-{name}"))?;
    let (index, ids) = imported(binaries, &dir)?;
    let fonts = FontIndex::default();
    let mut levels = [[0.0; 2]; 2];
    for (rank, timeline) in [
        timeline(&index, ids, tune)?,
        timeline(&index, ids, |_| Ok(()))?,
    ]
    .iter()
    .enumerate()
    {
        let graph = compile(timeline, common::assets(&index, &fonts), None, None)?;
        graph.validate()?;
        let file = common::render_lossless(binaries, &graph, &dir, &format!("{name}-{rank}"))?;
        levels[rank] = [level(binaries, &file, 0)?, level(binaries, &file, 1)?];
    }
    eprintln!(
        "{name} : réglé {:.1?} dB, plein {:.1?} dB",
        levels[0], levels[1]
    );
    let _ = fs::remove_dir_all(&dir);
    Ok((levels[0], levels[1]))
}

/// Tue : le solo ignoré au rendu, ou posé sur la mauvaise piste.
#[test]
fn a_solo_track_silences_the_others() -> TestResult {
    let Some(binaries) = common::ffmpeg("solo")? else {
        return Ok(());
    };
    let soloed = |timeline: &mut Timeline| -> TestResult {
        let hush = timeline.tracks().last().ok_or("aucune piste")?.id();
        timeline.track_mut(hush).ok_or("piste absente")?.solo = true;
        Ok(())
    };
    let (tuned, plain) = channels(&binaries, "solo", soloed)?;
    assert!(plain[0] > -30.0, "le sinus s'entend sans solo : {plain:?}");
    for side in tuned {
        assert!(
            side < SILENT,
            "le silence en solo tait le sinus : {side:.1} dB"
        );
    }
    Ok(())
}

/// Tue : le panoramique ignoré, ses canaux échangés, ou le canal gardé
/// baissé.
#[test]
fn a_pan_hard_left_empties_the_right_channel() -> TestResult {
    let Some(binaries) = common::ffmpeg("panoramique")? else {
        return Ok(());
    };
    let left = |timeline: &mut Timeline| -> TestResult {
        let video = timeline.tracks().first().ok_or("aucune piste")?.id();
        timeline.track_mut(video).ok_or("piste absente")?.pan = Pan::new(-100)?;
        Ok(())
    };
    let (tuned, plain) = channels(&binaries, "pan", left)?;
    assert!(
        tuned[1] < SILENT,
        "le canal droit est vide : {:.1} dB",
        tuned[1]
    );
    assert!(
        (tuned[0] - plain[0]).abs() < 0.5,
        "le canal gauche reste plein : {:.1} contre {:.1} dB",
        tuned[0],
        plain[0]
    );
    Ok(())
}
