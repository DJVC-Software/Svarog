//! Le volume et les fondus d'un clip (SV-391), rendus par un vrai ffmpeg
//! et mesurés au décibel.
//!
//! Une vidéo de deux secondes dont le son est un sinus à 440 Hz, posée
//! sur la piste vidéo ; sur une piste audio, une seconde de silence posée
//! à 1 s, pour que le rendu coupe la vidéo en deux pièces — `[0, 1)` et
//! `[1, 2)` — et qu'un fondu de sortie y passe d'une pièce à l'autre. Le
//! silence ne change rien au mélange : le niveau lu **est** le gain du
//! clip, relatif au même montage rendu sans réglage.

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
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Volume,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// `num / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit les deux médias du montage : l'image et son sinus, et le silence.
fn media(binaries: &FfmpegBinaries, dir: &Path) -> Result<(PathBuf, PathBuf), Box<dyn StdError>> {
    let (picture, hush) = (dir.join("picture.mp4"), dir.join("hush.wav"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    command.arg(picture.with_extension("mkv"));
    run(command, "média d'image")?;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=mono"]);
    command.args(["-t", "3", "-c:a", "pcm_s16le"]);
    command.arg(&hush);
    run(command, "média muet")?;
    Ok((picture.with_extension("mkv"), hush))
}

/// Le montage : le clip d'image sur `[0, 2)`, `tune` appliqué, et le
/// silence sur `[1, 2)` d'une piste audio.
fn timeline(
    index: &MediaIndex,
    (picture, hush): (MediaId, MediaId),
    tune: impl Fn(&mut Clip) -> TestResult,
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let media = index.media_ref(picture).ok_or("image absente")?;
    let source = TimeRange::new(at(0, 1)?, at(2, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, at(0, 1)?)?;
    tune(&mut clip)?;
    timeline.add_clip(video, clip)?;
    let media = index.media_ref(hush).ok_or("silence absent")?;
    let source = TimeRange::new(at(0, 1)?, at(1, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, at(1, 1)?)?;
    timeline.add_clip(audio, clip)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Rend `timeline` et rend le fichier écrit.
fn rendered(
    binaries: &FfmpegBinaries,
    (timeline, index): (&Timeline, &MediaIndex),
    dir: &Path,
    name: &str,
) -> Result<PathBuf, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let graph = compile(timeline, common::assets(index, &fonts), None, None)?;
    graph.validate()?;
    common::render_lossless(binaries, &graph, dir, name)
}

/// Le niveau moyen, en dB, de `[start, start + 0,05 s)` du son de `file`,
/// `start` en centièmes de seconde.
fn level(binaries: &FfmpegBinaries, file: &Path, start: i64) -> Result<f64, Box<dyn StdError>> {
    let written = |hundredths: i64| format!("{}.{:02}", hundredths / 100, hundredths % 100);
    let cut = format!(
        "atrim=start={}:end={},volumedetect",
        written(start),
        written(start + 5)
    );
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"]);
    command.arg(file);
    command.args(["-map", "0:a", "-af", &cut, "-f", "null", "-"]);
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

/// Le gain attendu `num/den`, en décibels.
fn decibels(num: i32, den: i32) -> f64 {
    20.0 * (f64::from(num) / f64::from(den)).log10()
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

/// Le niveau du clip réglé par `tune` à chacun des instants `starts`
/// (en centièmes), relatif au même montage sans réglage mesuré à 0,5 s.
fn relative(
    binaries: &FfmpegBinaries,
    name: &str,
    tune: impl Fn(&mut Clip) -> TestResult,
    starts: &[i64],
) -> Result<Vec<f64>, Box<dyn StdError>> {
    let dir = temp_dir(&format!("clip-sound-{name}"))?;
    let (index, ids) = imported(binaries, &dir)?;
    let plain = timeline(&index, ids, |_| Ok(()))?;
    let full = level(
        binaries,
        &rendered(binaries, (&plain, &index), &dir, "plain")?,
        50,
    )?;
    let tuned = timeline(&index, ids, tune)?;
    let file = rendered(binaries, (&tuned, &index), &dir, name)?;
    let mut levels = Vec::with_capacity(starts.len());
    for &start in starts {
        levels.push(level(binaries, &file, start)? - full);
    }
    eprintln!("{name} : plein {full:.1} dB, relatifs {levels:.1?}");
    let _ = fs::remove_dir_all(&dir);
    Ok(levels)
}

/// Fondu d'entrée d'une demi-seconde, de sortie d'une seconde et demie :
/// la descente commence dans la première pièce et finit dans la seconde.
/// Fenêtres de 50 ms, comparées au gain de la droite en leur milieu —
/// `(2 − t) / 1,5` à la descente.
///
/// Tue : les fondus oubliés, une rampe recommencée à chaque pièce, ou les
/// gains `silence` et `unity` d'`afade` échangés.
#[test]
fn a_clip_fades_in_and_out_across_the_pieces_it_plays() -> TestResult {
    let Some(binaries) = common::ffmpeg("fondus d'un clip")? else {
        return Ok(());
    };
    let faded = |clip: &mut Clip| -> TestResult {
        clip.fade_in = at(1, 2)?;
        clip.fade_out = at(3, 2)?;
        Ok(())
    };
    let levels = relative(&binaries, "faded", faded, &[0, 48, 90, 100, 170])?;
    let [start, middle, before_cut, after_cut, late] = levels[..] else {
        return Err("cinq mesures attendues".into());
    };
    assert!(start < -10.0, "le début du clip fond : {start:.1} dB");
    assert!(
        middle > -1.5,
        "entre les deux fondus, le plein : {middle:.1} dB"
    );
    assert!(
        (before_cut - decibels(1_075, 1_500)).abs() < 1.0,
        "{before_cut:.1} dB"
    );
    assert!(
        (after_cut - decibels(975, 1_500)).abs() < 1.0,
        "{after_cut:.1} dB"
    );
    assert!((late - decibels(275, 1_500)).abs() < 1.5, "{late:.1} dB");
    Ok(())
}

/// Tue : le volume du clip oublié au rendu, ou lu en pourcentage entier.
#[test]
fn a_clip_at_half_volume_is_six_decibels_under() -> TestResult {
    let Some(binaries) = common::ffmpeg("volume d'un clip")? else {
        return Ok(());
    };
    let halved = |clip: &mut Clip| -> TestResult {
        clip.volume = Volume::new(50)?;
        Ok(())
    };
    let levels = relative(&binaries, "halved", halved, &[50, 150])?;
    for half in levels {
        assert!(
            (half - decibels(1, 2)).abs() < 0.5,
            "un clip à 50 % : {half:.1} dB"
        );
    }
    Ok(())
}
