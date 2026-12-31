//! L'arrêt sur image, la lecture à l'envers et la rampe de vitesse
//! (SV-428), rendus par un vrai ffmpeg et mesurés sur l'export.
//!
//! La source dure deux secondes à 25 i/s : la trame `n` est d'un gris de
//! luminance `5n` en plage vidéo, si bien que le gris d'une trame rendue
//! dit quelle trame de la source elle montre — relu en plage pleine, la
//! trame 10 donne 40, la première 0, la dernière 255. Son son est un la à 440 Hz la première
//! seconde, du silence la seconde.

// Un rendu non joué se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Clip, Editor, FrameRate, IdGen, MediaRef, Ratio, SpeedRamp, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackId, TrackKind,
};

mod common;

use common::{probe, run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Écrit la source dans `dir`.
fn source(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("source.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args([
        "-f",
        "lavfi",
        "-i",
        "color=c=black:size=320x240:rate=25:duration=2,format=yuv420p,geq=lum=N*5:cb=128:cr=128",
    ]);
    command.args([
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=if(lt(t\\,1)\\,0.5*sin(2*PI*440*t)\\,0):s=48000:d=2",
    ]);
    command.args(["-c:v", "ffv1", "-c:a", "pcm_s16le"]);
    command.arg(&file);
    run(command, "source grise")?;
    Ok(file)
}

/// Un rendu écrit, de quoi le lire, et son dossier à effacer.
struct Rendered {
    binaries: FfmpegBinaries,
    file: PathBuf,
    dir: PathBuf,
}

/// Le rendu de la piste que `edit` monte depuis le média de la source,
/// nommé `name` ; `None` sans ffmpeg.
fn rendered(
    name: &str,
    edit: impl FnOnce(&mut Editor, &MediaRef, TrackId) -> TestResult,
) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-playback-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &source(&binaries, &dir)?)?;
    let media = index.media_ref(media).ok_or("source absente")?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let limit = NonZeroUsize::new(10).ok_or("profondeur nulle")?;
    let mut editor = Editor::new(Timeline::new(settings), limit);
    let track = editor.add_track(TrackKind::Video, "V1")?;
    edit(&mut editor, &media, track)?;
    let fonts = FontIndex::default();
    let graph = compile(
        editor.timeline(),
        common::assets(&index, &fonts),
        None,
        None,
    )?;
    graph.validate()?;
    let file = common::render_lossless(&binaries, &graph, &dir, name)?;
    Ok(Some(Rendered {
        binaries,
        file,
        dir,
    }))
}

/// Les deux secondes de la source posées à zéro.
fn whole(editor: &mut Editor, media: &MediaRef) -> Result<Clip, Box<dyn StdError>> {
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    Ok(Clip::new(editor.fresh()?, media, source, Timecode::ZERO)?)
}

impl Rendered {
    /// La luminance du centre de la trame `frame`, en plage pleine.
    fn shown(&self, frame: usize) -> Result<u8, Box<dyn StdError>> {
        let mut command = Command::new(self.binaries.ffmpeg());
        command.args(["-hide_banner", "-nostdin", "-v", "error"]);
        command.arg("-i").arg(&self.file);
        let filters = format!("select=eq(n\\,{frame}),format=gray,crop=1:1:160:120");
        command.args([
            "-vf",
            &filters,
            "-frames:v",
            "1",
            "-fps_mode",
            "passthrough",
        ]);
        command.args(["-f", "rawvideo", "-"]);
        let read = command.stdin(Stdio::null()).output()?;
        match read.stdout.as_slice() {
            [light] if read.status.success() => Ok(*light),
            _ => Err(format!("trame {frame} : {}", String::from_utf8_lossy(&read.stderr)).into()),
        }
    }

    /// Le volume moyen du son entre `from` et `to` secondes, en dB.
    fn loudness(&self, from: f64, to: f64) -> Result<f64, Box<dyn StdError>> {
        let mut command = Command::new(self.binaries.ffmpeg());
        command.args(["-hide_banner", "-nostdin"]);
        command.arg("-i").arg(&self.file);
        let filters = format!("atrim=start={from}:end={to},volumedetect");
        command.args(["-vn", "-af", &filters, "-f", "null", "-"]);
        let read = command.stdin(Stdio::null()).output()?;
        let said = String::from_utf8_lossy(&read.stderr);
        let mean = said
            .lines()
            .find_map(|line| line.split("mean_volume: ").nth(1))
            .and_then(|rest| rest.trim_end_matches(" dB").trim().parse().ok());
        mean.ok_or_else(|| format!("aucun volume : {said}").into())
    }

    /// Le nombre de trames de l'export.
    fn frames(&self) -> Result<usize, Box<dyn StdError>> {
        probe::frame_count(&self.binaries, &self.file)
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Tue : une image figée qui joue la suite de la source, ou qui sonne.
#[test]
fn a_frozen_frame_holds_the_same_image_two_seconds_in_silence() -> TestResult {
    let shot = rendered("fige", |editor, media, track| {
        // La trame 10 (0,4 s), tenue deux secondes : la forme que pose
        // `insert { freeze: "2" }`.
        let frame = Timecode::new(1, 25)?;
        let source = TimeRange::new(Timecode::new(2, 5)?, frame)?;
        let mut clip = Clip::new(editor.fresh()?, media, source, Timecode::ZERO)?;
        clip.speed = Ratio::new(1, 50)?;
        clip.freeze = true;
        editor.add_clip(track, clip)?;
        Ok(())
    })?;
    let Some(shot) = shot else {
        return Ok(());
    };
    let shown: Vec<u8> = [0, 10, 25, 49]
        .into_iter()
        .map(|frame| shot.shown(frame))
        .collect::<Result<_, _>>()?;
    let silence = shot.loudness(0.0, 2.0)?;
    eprintln!("figé : trames 0, 10, 25, 49 → {shown:?} ; son {silence} dB");
    assert_eq!(shot.frames()?, 50, "deux secondes à 25 i/s");
    assert!(
        shown.iter().all(|light| light.abs_diff(40) <= 2),
        "{shown:?}"
    );
    assert!(silence < -80.0, "le figé se tait : {silence} dB");
    Ok(())
}

/// Tue : un clip inversé qui joue à l'endroit, image ou son.
#[test]
fn a_reversed_clip_plays_its_last_frame_first_and_its_sound_backwards() -> TestResult {
    let shot = rendered("envers", |editor, media, track| {
        let mut clip = whole(editor, media)?;
        clip.reverse = true;
        editor.add_clip(track, clip)?;
        Ok(())
    })?;
    let Some(shot) = shot else {
        return Ok(());
    };
    let (first, last) = (shot.shown(0)?, shot.shown(49)?);
    let (early, late) = (shot.loudness(0.1, 0.9)?, shot.loudness(1.1, 1.9)?);
    eprintln!("envers : trame 0 → {first}, trame 49 → {last} ; son {early} dB puis {late} dB");
    assert!(first >= 250, "la dernière trame d'abord : {first}");
    assert!(last <= 2, "la première à la fin : {last}");
    assert!(early < -80.0 && late > -20.0, "{early} dB puis {late} dB");
    Ok(())
}

/// Tue : une rampe dont la durée ne suit pas ses vitesses.
#[test]
fn a_rising_ramp_lasts_what_its_speeds_say_and_ends_on_the_last_source_frame() -> TestResult {
    let shot = rendered("rampe", |editor, media, track| {
        let clip = whole(editor, media)?;
        let id = clip.id;
        editor.add_clip(track, clip)?;
        editor.ramp(id, SpeedRamp::Rising)?;
        Ok(())
    })?;
    let Some(shot) = shot else {
        return Ok(());
    };
    // 0,4 s de source par morceau, à ½, ¾, 1, 1½ et 2 : 20, 13, 10, 7 et
    // 5 trames.
    let frames = shot.frames()?;
    let (second, last) = (shot.shown(20)?, shot.shown(frames - 1)?);
    eprintln!("rampe : {frames} trames ; trame 20 → {second}, dernière → {last}");
    assert_eq!(frames, 55);
    assert!(
        second.abs_diff(40) <= 2,
        "le deuxième morceau lit la trame 10 : {second}"
    );
    assert!(last >= 250, "la fin de la source : {last}");
    Ok(())
}
