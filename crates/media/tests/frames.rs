//! Les trames que ffmpeg rend des fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5) : couleurs du motif `testsrc`, dimensions par
//! classe, latence. Les refus (instant hors durée, média sans image, fichier
//! corrompu ou absent, délai) sont dans `frames_errors.rs`.
//!
//! Les couleurs attendues sont celles du générateur `testsrc` lui-même,
//! avant tout encodage, mesurées une fois par
//! `ffmpeg -f lavfi -i testsrc=size=1920x1080:rate=25 -ss 5 -frames:v 1
//! -f rawvideo -pix_fmt rgba` — jamais celles que l'adaptateur rend. La
//! tolérance absorbe l'aller-retour yuv420p et H.264 (un ou deux niveaux
//! sur cette fixture).
//!
//! Chaque extraction est chronométrée et consignée dans
//! `target/perf/media-frames.log`, une ligne par appel ; `docs/perf/media.md`
//! reprend ces mesures et dit comment les refaire.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à extraire et les tests rendent
//! `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en disant quoi
//! lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::time::{Duration, Instant};

use svarog_media::{FfmpegFrameSource, FfprobeProber, Frame, FrameSize, FrameSource, PixelFormat};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

/// Tolérance par canal sur une couleur unie du motif, l'aller-retour
/// yuv420p et H.264 compris.
const FLAT_TOLERANCE: u8 = 8;

/// Tolérance par canal dans le dégradé défilant du motif, qui avance de dix
/// à onze niveaux par trame : une trame voisine est hors tolérance, le bruit
/// d'encodage (un ou deux niveaux) dedans.
const GRADIENT_TOLERANCE: u8 = 6;

// Oracle indépendant de l'adaptateur : le système résout `ffmpeg` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

fn target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")
}

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(|| target_dir().join("fixtures"), PathBuf::from)
}

/// Une ligne par extraction : opération, fixture, classe, instant, durée.
fn record_latency(
    fixture: &str,
    size: FrameSize,
    t: Timecode,
    elapsed: Duration,
) -> Result<(), Box<dyn StdError>> {
    let dir = target_dir().join("perf");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("media-frames.log"))?;
    writeln!(
        log,
        "frame_at\t{fixture}\t{size:?}\t{t}\t{} ms",
        elapsed.as_millis()
    )?;
    Ok(())
}

/// La trame de `fixture` à `t` dans la classe `size`, chronométrée ;
/// `None` sans ffmpeg sur ce poste.
fn frame(
    fixture: &str,
    t: Timecode,
    size: FrameSize,
) -> Result<Option<Arc<Frame>>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let dir = fixtures_dir();
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let source = FfmpegFrameSource::new(PathBuf::from("ffmpeg"), prober, Duration::from_secs(30));
    let started = Instant::now();
    let frame = source.frame_at(&dir.join(fixture), t, size)?;
    record_latency(fixture, size, t, started.elapsed())?;
    Ok(Some(frame))
}

fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

fn pixel(frame: &Frame, x: u32, y: u32) -> Result<[u8; 4], Box<dyn StdError>> {
    let offset = usize::try_from((y * frame.width + x) * 4)?;
    Ok(<[u8; 4]>::try_from(&frame.data[offset..offset + 4])?)
}

fn assert_colour(actual: [u8; 4], expected: [u8; 4], tolerance: u8) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= tolerance);
    assert!(
        close,
        "couleur {actual:?}, attendu {expected:?} à ±{tolerance} par canal"
    );
}

fn assert_layout(frame: &Frame, width: u32, height: u32) {
    assert_eq!((frame.width, frame.height), (width, height));
    assert_eq!(frame.format, PixelFormat::Rgba8);
    assert_eq!(
        frame.data.len(),
        usize::try_from(width * height * 4).unwrap_or(usize::MAX)
    );
}

#[test]
fn the_1080p_frame_at_5s_is_yellow_at_its_centre() -> TestResult {
    let t = seconds(5, 1)?;
    let Some(frame) = frame("testsrc-1080p-10s.mp4", t, FrameSize::Native)? else {
        return Ok(());
    };
    assert_layout(&frame, 1920, 1080);
    assert_eq!(frame.pts, t);
    // Le centre du motif est dans la barre jaune, à un pixel de la bleue.
    assert_colour(pixel(&frame, 960, 540)?, [255, 255, 0, 255], FLAT_TOLERANCE);
    Ok(())
}

#[test]
fn the_1080p_frame_at_5s_is_the_frame_at_5s_not_a_neighbour() -> TestResult {
    let Some(frame) = frame("testsrc-1080p-10s.mp4", seconds(5, 1)?, FrameSize::Native)? else {
        return Ok(());
    };
    // Dans le dégradé défilant, le bleu vaut 192 à 5 s, 181 une trame avant,
    // 202 une trame après (générateur, avant encodage).
    assert_colour(
        pixel(&frame, 960, 850)?,
        [0, 255, 192, 255],
        GRADIENT_TOLERANCE,
    );
    Ok(())
}

#[test]
fn a_proxy_frame_of_the_4k_fixture_is_960_by_540() -> TestResult {
    let Some(frame) = frame("testsrc-4k-5s.mp4", seconds(2, 1)?, FrameSize::Proxy)? else {
        return Ok(());
    };
    assert_layout(&frame, 960, 540);
    Ok(())
}

#[test]
fn a_thumbnail_frame_of_the_1080p_fixture_is_320_by_180() -> TestResult {
    let Some(frame) = frame(
        "testsrc-1080p-10s.mp4",
        seconds(5, 1)?,
        FrameSize::Thumbnail,
    )?
    else {
        return Ok(());
    };
    assert_layout(&frame, 320, 180);
    Ok(())
}
