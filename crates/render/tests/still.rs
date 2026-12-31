//! Un logo — une image fixe png — posé sur une piste vidéo supérieure
//! pendant plusieurs secondes (SV-401), rendu par un vrai ffmpeg et lu au
//! pixel.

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
    Clip, FrameRate, IdGen, Level, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transform,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Écrit `name` par ffmpeg depuis la source `lavfi` `source`, avec
/// `extra` avant le fichier de sortie.
fn written(
    binaries: &FfmpegBinaries,
    dir: &Path,
    (name, source): (&str, &str),
    extra: &[&str],
) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join(name);
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", source]);
    command.args(extra).arg(&file);
    run(command, name)?;
    Ok(file)
}

/// Quatre secondes de bleu sur V1, et sur V2 un logo rouge de 80 × 60
/// posé de 0,48 s à 3,48 s, décalé dans le coin haut gauche.
fn rendered(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let blue = written(
        binaries,
        dir,
        ("blue.mkv", "color=c=blue:size=320x240:rate=25"),
        &["-t", "4", "-c:v", "ffv1", "-pix_fmt", "yuv444p"],
    )?;
    let logo = written(
        binaries,
        dir,
        ("logo.png", "color=c=red:size=80x60"),
        &["-frames:v", "1"],
    )?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let blue = index.import(&prober, &mut ids, &blue)?;
    let logo = index.import(&prober, &mut ids, &logo)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let blue = index.media_ref(blue).ok_or("bleu absent")?;
    let whole = TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &blue, whole, Timecode::ZERO)?;
    timeline.add_clip(below, clip)?;
    let logo = index.media_ref(logo).ok_or("logo absent")?;
    let shown = TimeRange::new(Timecode::ZERO, Timecode::new(3, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &logo, shown, Timecode::new(12, 25)?)?;
    // L'image de 80 × 60 est agrandie au cadre (320 × 240), puis réduite
    // au quart et décalée : elle tient `[0, 80) × [0, 60)`.
    clip.transform = Transform {
        scale: svarog_timeline::Animated::Fixed(Level::new(25)?),
        x: svarog_timeline::Animated::Fixed(Level::new(-120)?),
        y: svarog_timeline::Animated::Fixed(Level::new(-90)?),
        ..Transform::IDENTITY
    };
    timeline.add_clip(above, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    common::render_lossless(binaries, &graph, dir, "logo")
}

/// Tue : une image fixe ouverte sans boucle — le logo ne tiendrait
/// qu'une trame —, refusée à l'import faute de durée, ou posée sur un
/// fond opaque qui masquerait V1.
#[test]
fn a_png_logo_on_an_upper_track_is_shown_for_its_whole_clip() -> TestResult {
    let Some(binaries) = common::ffmpeg("still-logo")? else {
        return Ok(());
    };
    let dir = temp_dir("still-logo")?;
    let file = rendered(&binaries, &dir)?;
    assert_eq!(common::probe::frame_count(&binaries, &file)?, 100);
    let pixel = |frame: usize, at: (u32, u32)| common::probe::pixel(&binaries, &file, frame, at);
    let red = |[r, g, b]: [u8; 3]| r > 220 && g < 35 && b < 35;
    let blue = |[r, g, b]: [u8; 3]| b > 220 && r < 35 && g < 35;
    assert!(blue(pixel(5, (40, 30))?), "avant le logo");
    for frame in [13, 50, 86] {
        assert!(red(pixel(frame, (40, 30))?), "le logo, trame {frame}");
        assert!(blue(pixel(frame, (200, 150))?), "V1 autour, trame {frame}");
    }
    assert!(blue(pixel(90, (40, 30))?), "après le logo");
    // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
