//! La correction de couleur d'un clip (SV-397), rendue par un vrai ffmpeg
//! et lue au pixel.
//!
//! Une seconde d'une couleur unie, 160 × 240, posée sur une timeline de
//! 320 × 240 : la source est plus étroite que le cadre, qui la centre
//! entre deux bandes noires de 80 pixels. Le centre dit ce que la
//! correction fait de l'image ; une bande, qu'elle ne touche pas le noir
//! ajouté autour.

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
    Clip, ColorGrade, FrameRate, IdGen, Level, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;
/// Le centre de l'image, et un point de la bande noire de gauche.
const CENTRE: (u32, u32) = (160, 120);
const BAND: (u32, u32) = (20, 120);

/// Écrit deux secondes de `color` dans `dir`.
fn solid(binaries: &FfmpegBinaries, dir: &Path, color: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("solid.mkv");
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
    command
        .arg("-i")
        .arg(format!("color=c={color}:size=160x240:rate=25"));
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "média uni")?;
    Ok(file)
}

/// Les pixels `CENTRE` et `BAND` du rendu d'une seconde de `color`
/// corrigée par `grade` ; `None` sans ffmpeg.
fn rendered(
    name: &str,
    color: &str,
    grade: ColorGrade,
) -> Result<Option<[[u8; 3]; 2]>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-color-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &solid(&binaries, &dir, color)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.color = grade;
    timeline.add_clip(video, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let file = common::render_lossless(&binaries, &graph, &dir, name)?;
    let read = |at| common::probe::pixel(&binaries, &file, FRAME, at);
    let pixels = [read(CENTRE)?, read(BAND)?];
    eprintln!("{name} : centre {:?}, bande {:?}", pixels[0], pixels[1]);
    // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
    let _ = fs::remove_dir_all(&dir);
    Ok(Some(pixels))
}

/// La moyenne des trois composantes.
fn light([r, g, b]: [u8; 3]) -> u16 {
    (u16::from(r) + u16::from(g) + u16::from(b)) / 3
}

/// Tue : une correction posée après le `pad`, qui éclaircirait les bandes.
#[test]
fn brightness_lifts_a_grey_and_leaves_the_black_bands_black() -> TestResult {
    let grade = ColorGrade {
        brightness: Level::new(30)?,
        ..ColorGrade::NEUTRAL
    };
    let Some([plain, _]) = rendered("plain", "0x808080", ColorGrade::NEUTRAL)? else {
        return Ok(());
    };
    let Some([centre, band]) = rendered("brightness", "0x808080", grade)? else {
        return Ok(());
    };
    assert!(
        light(centre) > light(plain) + 40,
        "{centre:?} contre {plain:?}"
    );
    assert!(light(band) < 10, "la bande reste noire : {band:?}");
    Ok(())
}

/// Un gris sous le milieu s'en écarte : il fonce.
///
/// Tue : le contraste oublié, ou écrit en entier plutôt qu'en rapport.
#[test]
fn contrast_pushes_a_dark_grey_further_from_the_middle() -> TestResult {
    let grade = ColorGrade {
        contrast: Level::new(200)?,
        ..ColorGrade::NEUTRAL
    };
    let Some([centre, _]) = rendered("contrast", "0x606060", grade)? else {
        return Ok(());
    };
    assert!(light(centre) < 80, "{centre:?}");
    Ok(())
}

/// Tue : la saturation oubliée, ou lue sur la mauvaise échelle.
#[test]
fn no_saturation_turns_a_red_grey() -> TestResult {
    let grade = ColorGrade {
        saturation: Level::new(0)?,
        ..ColorGrade::NEUTRAL
    };
    let Some([[r, g, b], _]) = rendered("saturation", "red", grade)? else {
        return Ok(());
    };
    let spread = r.max(g).max(b) - r.min(g).min(b);
    assert!(spread < 12, "gris attendu : {r} {g} {b}");
    Ok(())
}

/// Tue : la température oubliée, ou de sens inversé.
#[test]
fn a_low_temperature_warms_a_grey() -> TestResult {
    let grade = ColorGrade {
        temperature: Level::new(3000)?,
        ..ColorGrade::NEUTRAL
    };
    let Some([[r, _, b], _]) = rendered("temperature", "0x808080", grade)? else {
        return Ok(());
    };
    assert!(
        r > b.saturating_add(20),
        "plus rouge que bleu : {r} contre {b}"
    );
    Ok(())
}

/// Tue : le gamma oublié, ou de sens inversé.
#[test]
fn a_gamma_above_one_lightens_a_dark_grey() -> TestResult {
    let grade = ColorGrade {
        gamma: Level::new(200)?,
        ..ColorGrade::NEUTRAL
    };
    let Some([centre, _]) = rendered("gamma", "0x606060", grade)? else {
        return Ok(());
    };
    assert!(light(centre) > 116, "{centre:?}");
    Ok(())
}
