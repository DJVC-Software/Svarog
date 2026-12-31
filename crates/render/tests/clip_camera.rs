//! Les mouvements de caméra d'un clip (SV-431), rendus par un vrai ffmpeg
//! et mesurés au pixel sur l'export.
//!
//! Un carré noir de 100 px au centre d'un fond blanc 320 × 240 à 25 i/s,
//! posé à 1 s sur la piste : la largeur du carré sur la ligne du milieu
//! dit le zoom, son centre le décalage, les coins blancs qu'aucun bord
//! noir n'entre.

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
    Clip, FrameRate, IdGen, Level, Motion, Punch, Shake, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La largeur du cadre.
const WIDTH: usize = 320;
/// La ligne du milieu.
const MIDDLE: u32 = 120;

/// Écrit deux secondes du carré noir sur fond blanc dans `dir`.
fn square(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("carre.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
    ]);
    command.args([
        "-i",
        "color=c=white:size=320x240:rate=25,drawbox=x=110:y=70:w=100:h=100:color=black:t=fill",
    ]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv420p"]);
    command.arg(&file);
    run(command, "carré noir")?;
    Ok(file)
}

/// Le punch de 14 % à 6/5 s (trame 30) et le tremblement de force 100 de
/// 2 s à 2,5 s (trames 50 à 62).
fn moves() -> Result<Motion, Box<dyn StdError>> {
    Ok(Motion {
        punch: vec![Punch {
            at: Timecode::new(6, 5)?,
            strength: Level::new(14)?,
        }],
        shake: vec![Shake {
            at: Timecode::new(2, 1)?,
            duration: Timecode::new(1, 2)?,
            strength: Level::new(100)?,
        }],
        pulse: None,
    })
}

/// Le rendu du carré posé à 1 s, filmé par `motion`, nommé `name`.
fn rendered(name: &str, motion: Motion) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-camera-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &square(&binaries, &dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("carré absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(1, 1)?)?;
    clip.motion = motion;
    timeline.add_clip(video, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let file = common::render_lossless(&binaries, &graph, &dir, name)?;
    Ok(Some(Rendered {
        binaries,
        file,
        dir,
    }))
}

/// Un rendu écrit, de quoi le lire, et son dossier à effacer.
struct Rendered {
    binaries: FfmpegBinaries,
    file: PathBuf,
    dir: PathBuf,
}

impl Rendered {
    /// La luminance approchée de chaque pixel de la ligne `y` de la trame
    /// `frame`.
    fn row(&self, frame: usize, y: u32) -> Result<Vec<u8>, Box<dyn StdError>> {
        let mut command = Command::new(self.binaries.ffmpeg());
        command.args(["-hide_banner", "-nostdin", "-v", "error"]);
        command.arg("-i").arg(&self.file);
        let filters = format!("select=eq(n\\,{frame}),format=rgb24,crop={WIDTH}:1:0:{y}");
        command.args([
            "-vf",
            &filters,
            "-frames:v",
            "1",
            "-fps_mode",
            "passthrough",
        ]);
        command.args(["-f", "rawvideo", "-"]);
        let probed = command.stdin(Stdio::null()).output()?;
        if !probed.status.success() || probed.stdout.len() != 3 * WIDTH {
            let stderr = String::from_utf8_lossy(&probed.stderr);
            return Err(format!("ligne {y} de la trame {frame} : {stderr}").into());
        }
        let (pixels, _) = probed.stdout.as_chunks::<3>();
        let light = |[r, g, b]: [u8; 3]| (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
        Ok(pixels
            .iter()
            .map(|rgb| u8::try_from(light(*rgb)).unwrap_or(u8::MAX))
            .collect())
    }

    /// La largeur du carré et la place de son centre sur la ligne du
    /// milieu de la trame `frame`, en pixels depuis le centre du cadre.
    fn square(&self, frame: usize) -> Result<(usize, f64), Box<dyn StdError>> {
        let dark: Vec<usize> = self
            .row(frame, MIDDLE)?
            .iter()
            .enumerate()
            .filter(|(_, light)| **light < 128)
            .map(|(x, _)| x)
            .collect();
        let (Some(first), Some(last)) = (dark.first(), dark.last()) else {
            return Err(format!("aucun carré sur la trame {frame}").into());
        };
        #[expect(clippy::cast_precision_loss, reason = "quelques centaines de pixels")]
        let centre = (first + last + 1) as f64 / 2.0 - WIDTH as f64 / 2.0;
        Ok((last + 1 - first, centre))
    }

    /// Vrai si les quatre coins de la trame `frame` sont blancs.
    fn corners_white(&self, frame: usize) -> Result<bool, Box<dyn StdError>> {
        for y in [1, 238] {
            let row = self.row(frame, y)?;
            if row[1] < 200 || row[WIDTH - 2] < 200 {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Tue : un punch oublié, compté depuis le début du clip et non de la
/// piste, qui ne retombe pas, ou retombe trop tôt.
#[test]
fn a_punch_grows_the_image_at_its_peak_and_is_gone_after_six_tenths() -> TestResult {
    let Some(shot) = rendered("punch", moves()?)? else {
        return Ok(());
    };
    let (before, _) = shot.square(29)?;
    let (peak, _) = shot.square(30)?;
    let (after, _) = shot.square(45)?;
    eprintln!("carré : {before} px avant, {peak} px au pic, {after} px 0,6 s après");
    assert!(before.abs_diff(100) <= 1, "avant le punch : {before}");
    assert!(peak.abs_diff(114) <= 2, "au pic, 14 % de plus : {peak}");
    assert!(after.abs_diff(100) <= 1, "retombé : {after}");
    Ok(())
}

/// Tue : un tremblement qui ne décale rien, qui dure au-delà de sa
/// durée, ou qui laisse entrer le noir du fond par un bord.
#[test]
fn a_shake_moves_the_image_without_a_black_edge_and_stops_after() -> TestResult {
    let Some(shot) = rendered("tremblement", moves()?)? else {
        return Ok(());
    };
    let mut furthest: f64 = 0.0;
    for frame in 50..62 {
        let (_, centre) = shot.square(frame)?;
        furthest = furthest.max(centre.abs());
        assert!(
            shot.corners_white(frame)?,
            "un bord noir à la trame {frame}"
        );
    }
    let (width, centre) = shot.square(64)?;
    eprintln!("décalage : jusqu'à {furthest} px pendant, {centre} px après");
    assert!(
        furthest >= 3.0,
        "le tremblement ne décale rien : {furthest}"
    );
    assert!(
        centre.abs() <= 0.5 && width.abs_diff(100) <= 1,
        "{width} {centre}"
    );
    Ok(())
}

/// Tue : un tirage qui changerait d'un rendu à l'autre (`random()`
/// d'ffmpeg, une graine de l'horloge).
#[test]
fn a_shake_is_the_same_from_one_render_to_the_next() -> TestResult {
    let (Some(first), Some(second)) = (
        rendered("tremblement-un", moves()?)?,
        rendered("tremblement-deux", moves()?)?,
    ) else {
        return Ok(());
    };
    let hashes = |shot: &Rendered| common::probe::frame_hashes(&shot.binaries, &shot.file, None);
    assert_eq!(hashes(&first)?, hashes(&second)?);
    Ok(())
}
