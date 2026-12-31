//! Les effets d'un clip et le ducking d'une piste (SV-414), rendus par un
//! vrai ffmpeg et mesurés au décibel.
//!
//! Une vidéo de trois secondes dont le son est choisi par l'épreuve (sinus grave, fort ou
//! faible, souffle), sur la piste vidéo ; sur une piste audio, une seconde de silence à 1 s :
//! la « voix » sous laquelle la vidéo peut baisser. Chaque niveau se compare au même montage
//! rendu sans réglage.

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
    Clip, ClipEffects, Duck, FrameRate, IdGen, Level, MediaId, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le réglage d'une épreuve.
type Tune<'a> = &'a dyn Fn(&mut Timeline) -> TestResult;

/// `num / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Écrit l'image et son son `sound` (une source `lavfi`), et le silence.
fn media(
    binaries: &FfmpegBinaries,
    dir: &Path,
    sound: &str,
) -> Result<(PathBuf, PathBuf), Box<dyn StdError>> {
    let (picture, hush) = (dir.join("picture.mkv"), dir.join("hush.wav"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i", sound]);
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

/// Le montage : l'image et son son sur `[0, 3)` de la piste vidéo, le
/// silence sur `[1, 2)` d'une piste audio ; `tune` appliqué.
fn timeline(
    index: &MediaIndex,
    (picture, hush): (MediaId, MediaId),
    tune: Tune<'_>,
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let picture = index.media_ref(picture).ok_or("image absente")?;
    let clip = Clip::new(
        timeline.fresh()?,
        &picture,
        TimeRange::new(at(0, 1)?, at(3, 1)?)?,
        at(0, 1)?,
    )?;
    timeline.add_clip(video, clip)?;
    let hush = index.media_ref(hush).ok_or("silence absent")?;
    let clip = Clip::new(
        timeline.fresh()?,
        &hush,
        TimeRange::new(at(0, 1)?, at(1, 1)?)?,
        at(1, 1)?,
    )?;
    timeline.add_clip(audio, clip)?;
    tune(&mut timeline)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Le niveau moyen, en dB, du son de `file` sur `[from, to)` secondes.
fn level(
    binaries: &FfmpegBinaries,
    file: &Path,
    (from, to): (f64, f64),
) -> Result<f64, Box<dyn StdError>> {
    let filter = format!("atrim=start={from}:end={to},volumedetect");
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

/// Le montage sur `sound`, rendu réglé par `tune` puis sans réglage ; le
/// fichier de chacun, et le dossier à effacer.
fn rendered(
    binaries: &FfmpegBinaries,
    (name, sound): (&str, &str),
    tune: Tune<'_>,
) -> Result<([PathBuf; 2], PathBuf), Box<dyn StdError>> {
    let dir = temp_dir(&format!("effects-{name}"))?;
    let (picture, hush) = media(binaries, &dir, sound)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = (
        index.import(&prober, &mut ids, &picture)?,
        index.import(&prober, &mut ids, &hush)?,
    );
    let fonts = FontIndex::default();
    let plain: Tune<'_> = &|_| Ok(());
    let mut files = Vec::new();
    for (rank, tune) in [tune, plain].into_iter().enumerate() {
        let graph = compile(
            &timeline(&index, media, tune)?,
            common::assets(&index, &fonts),
            None,
            None,
        )?;
        graph.validate()?;
        files.push(common::render_lossless(
            binaries,
            &graph,
            &dir,
            &format!("{name}-{rank}"),
        )?);
    }
    let files: [PathBuf; 2] = files.try_into().map_err(|_| "deux rendus attendus")?;
    Ok((files, dir))
}

/// Ce que `tune` change au niveau du son `sound` sur `[0,5 s, 2,5 s)`, en
/// dB : le réglé moins le plein.
fn change(
    binaries: &FfmpegBinaries,
    (name, sound): (&str, &str),
    tune: Tune<'_>,
) -> Result<f64, Box<dyn StdError>> {
    let ([tuned, plain], dir) = rendered(binaries, (name, sound), tune)?;
    let window = (0.5, 2.5);
    let (tuned, plain) = (
        level(binaries, &tuned, window)?,
        level(binaries, &plain, window)?,
    );
    eprintln!("{name} : réglé {tuned:.1} dB, plein {plain:.1} dB");
    let _ = fs::remove_dir_all(&dir);
    Ok(tuned - plain)
}

/// Les effets du clip de la piste vidéo réglés par `tune`.
fn effects(tune: impl Fn(&mut ClipEffects) -> TestResult) -> impl Fn(&mut Timeline) -> TestResult {
    move |timeline| {
        let track = timeline.tracks().first().ok_or("aucune piste")?;
        let (track, id) = (
            track.id(),
            track.clips().values().next().ok_or("aucun clip")?.id,
        );
        let mut clip = timeline.remove_clip(id).ok_or("clip absent")?;
        tune(&mut clip.effects)?;
        timeline.add_clip(track, clip)?;
        Ok(())
    }
}

/// Tue : les graves perdus, ou posés sur les aigus.
#[test]
fn twelve_decibels_of_bass_raise_a_low_tone() -> TestResult {
    let Some(binaries) = common::ffmpeg("graves")? else {
        return Ok(());
    };
    let tune = effects(|effects| {
        effects.low = Level::new(12)?;
        Ok(())
    });
    let raised = change(
        &binaries,
        ("graves", "sine=frequency=50:sample_rate=48000"),
        &tune,
    )?;
    assert!(
        raised > 8.0,
        "les graves montent un sinus de 50 Hz : {raised:+.1} dB"
    );
    Ok(())
}

/// Tue : la voix claire sans passe-haut.
#[test]
fn the_clear_voice_lowers_a_rumble() -> TestResult {
    let Some(binaries) = common::ffmpeg("voix-claire")? else {
        return Ok(());
    };
    let tune = effects(|effects| {
        effects.clear_voice = true;
        Ok(())
    });
    let lowered = change(
        &binaries,
        ("voix-claire", "sine=frequency=30:sample_rate=48000"),
        &tune,
    )?;
    assert!(
        lowered < -10.0,
        "la voix claire coupe un grondement de 30 Hz : {lowered:+.1} dB"
    );
    Ok(())
}

/// Le compresseur à fond baisse un son fort et relève un son faible. Tue : le compresseur
/// absent, ou sans gain de rattrapage.
#[test]
fn the_compressor_lowers_a_loud_sound_and_raises_a_quiet_one() -> TestResult {
    let Some(binaries) = common::ffmpeg("compresseur")? else {
        return Ok(());
    };
    let tune = effects(|effects| {
        effects.compress = Level::new(100)?;
        Ok(())
    });
    let loud = "sine=frequency=440:sample_rate=48000,volume=7";
    let quiet = "sine=frequency=440:sample_rate=48000,volume=0.1";
    let lowered = change(&binaries, ("compresseur-fort", loud), &tune)?;
    let raised = change(&binaries, ("compresseur-faible", quiet), &tune)?;
    assert!(lowered < -6.0, "un son fort baisse : {lowered:+.1} dB");
    assert!(raised > 6.0, "un son faible monte : {raised:+.1} dB");
    Ok(())
}

/// Tue : la réduction de bruit absente, ou trop faible pour s'entendre.
#[test]
fn the_noise_reduction_lowers_a_hiss() -> TestResult {
    let Some(binaries) = common::ffmpeg("souffle")? else {
        return Ok(());
    };
    let tune = effects(|effects| {
        effects.denoise = Level::new(100)?;
        Ok(())
    });
    let hiss = "anoisesrc=amplitude=0.003:color=white:sample_rate=48000";
    let lowered = change(&binaries, ("souffle", hiss), &tune)?;
    assert!(lowered < -10.0, "le souffle baisse : {lowered:+.1} dB");
    Ok(())
}

/// La piste vidéo baisse de 12 dB sous la voix, posée sur `[1, 2)` : plus
/// basse au milieu de la voix, revenue après.
///
/// Tue : le ducking ignoré, posé hors des instants de la voix, ou qui ne remonte pas.
#[test]
fn a_ducked_track_is_lower_while_the_voice_plays_and_comes_back() -> TestResult {
    let Some(binaries) = common::ffmpeg("ducking")? else {
        return Ok(());
    };
    let ducked = |timeline: &mut Timeline| -> TestResult {
        let voice = timeline.tracks().last().ok_or("aucune piste")?.id();
        let video = timeline.tracks().first().ok_or("aucune piste")?.id();
        let depth = Level::new(12)?;
        timeline.track_mut(video).ok_or("piste absente")?.duck = Some(Duck {
            under: voice,
            depth,
        });
        Ok(())
    };
    let sound = ("ducking", "sine=frequency=440:sample_rate=48000");
    let ([tuned, plain], dir) = rendered(&binaries, sound, &ducked)?;
    let during = level(&binaries, &tuned, (1.3, 1.7))? - level(&binaries, &plain, (1.3, 1.7))?;
    let after = level(&binaries, &tuned, (2.4, 2.9))? - level(&binaries, &plain, (2.4, 2.9))?;
    eprintln!("ducking : pendant {during:+.1} dB, après {after:+.1} dB");
    let _ = fs::remove_dir_all(&dir);
    assert!(
        (during + 12.0).abs() < 0.5,
        "12 dB de moins pendant la voix : {during:+.1} dB"
    );
    assert!(after.abs() < 0.5, "revenue après la voix : {after:+.1} dB");
    Ok(())
}
