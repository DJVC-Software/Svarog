//! Deux pistes vidéo superposées (SV-401), rendues par un vrai ffmpeg et
//! lues au pixel.
//!
//! Deux secondes de bleu pur sur « V1 », et sur « V2 » une seconde de
//! rouge pur posée à 1 s, 320 × 240 à 25 i/s : chaque pixel lu dit sans
//! ambiguïté s'il vient du dessus, du dessous ou des deux.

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
    Clip, FrameRate, IdGen, Level, MediaId, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind, Transform,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Une trame où V2 n'a rien (0,48 s), une où elle joue (1,48 s).
const BELOW_ONLY: usize = 12;
const STACKED: usize = 37;

/// Écrit deux secondes de `color` dans `dir`.
fn plain(binaries: &FfmpegBinaries, dir: &Path, color: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join(format!("{color}.mkv"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    let source = format!("color=c={color}:size=320x240:rate=25");
    command.args(["-f", "lavfi", "-i", &source]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "média uni")?;
    Ok(file)
}

/// Un clip de `media` de `seconds` secondes, à poser à `at`.
fn lay(
    timeline: &mut Timeline,
    index: &MediaIndex,
    media: MediaId,
    (at, seconds): (i64, i64),
) -> Result<Clip, Box<dyn StdError>> {
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(seconds, 1)?)?;
    Ok(Clip::new(
        timeline.fresh()?,
        &media,
        source,
        Timecode::new(at, 1)?,
    )?)
}

/// Le rendu du bleu sous le rouge transformé par `transform`.
fn rendered(name: &str, transform: Transform) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("tracks-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let blue = index.import(&prober, &mut ids, &plain(&binaries, &dir, "blue")?)?;
    let red = index.import(&prober, &mut ids, &plain(&binaries, &dir, "red")?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let clip = lay(&mut timeline, &index, blue, (0, 2))?;
    timeline.add_clip(below, clip)?;
    let mut clip = lay(&mut timeline, &index, red, (1, 1))?;
    clip.transform = transform;
    timeline.add_clip(above, clip)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let file = common::render_lossless(&binaries, &graph, &dir, name)?;
    let frames = common::probe::frame_count(&binaries, &file)?;
    Ok(Some(Rendered {
        binaries,
        file,
        frames,
        dir,
    }))
}

/// Un rendu écrit, de quoi le lire, et son dossier à effacer.
struct Rendered {
    binaries: FfmpegBinaries,
    file: PathBuf,
    frames: usize,
    dir: PathBuf,
}

impl Rendered {
    /// Le pixel `at` de la trame `frame`, en RGB.
    fn pixel(&self, frame: usize, at: (u32, u32)) -> Result<[u8; 3], Box<dyn StdError>> {
        common::probe::pixel(&self.binaries, &self.file, frame, at)
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn is_red([r, g, b]: [u8; 3]) -> bool {
    r > 220 && g < 35 && b < 35
}
fn is_blue([r, g, b]: [u8; 3]) -> bool {
    b > 220 && r < 35 && g < 35
}

/// Tue : la pile à l'envers, le dessus absent, ou un trou du dessus
/// opaque qui noircirait la première seconde.
#[test]
fn the_upper_track_covers_the_lower_one_only_where_it_plays() -> TestResult {
    let Some(shot) = rendered("cover", Transform::IDENTITY)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 50);
    for at in [(2, 2), (160, 120), (317, 237)] {
        let below = shot.pixel(BELOW_ONLY, at)?;
        assert!(is_blue(below), "le trou de V2 laisse voir V1 : {below:?}");
        let stacked = shot.pixel(STACKED, at)?;
        assert!(is_red(stacked), "V2 couvre V1 : {stacked:?}");
    }
    Ok(())
}

/// Une image dans l'image : le rouge réduit de moitié au centre, le bleu
/// tout autour.
///
/// Tue : un fond de clip transformé resté noir et opaque sur V2.
#[test]
fn a_scaled_upper_clip_shows_the_lower_track_around_it() -> TestResult {
    let small = Transform {
        scale: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("picture-in-picture", small)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 50);
    for at in [(20, 20), (300, 220), (60, 120)] {
        let around = shot.pixel(STACKED, at)?;
        assert!(is_blue(around), "autour de l'image réduite : {around:?}");
    }
    let inside = shot.pixel(STACKED, (160, 120))?;
    assert!(is_red(inside), "l'image réduite : {inside:?}");
    Ok(())
}

/// Tue : un recadrage du dessus qui rend du noir au lieu du dessous.
#[test]
fn a_cropped_edge_of_an_upper_clip_shows_the_lower_track() -> TestResult {
    let cropped = Transform {
        crop_left: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("crop", cropped)? else {
        return Ok(());
    };
    let left = shot.pixel(STACKED, (60, 120))?;
    assert!(is_blue(left), "le bord ôté : {left:?}");
    let right = shot.pixel(STACKED, (260, 120))?;
    assert!(is_red(right), "le reste : {right:?}");
    Ok(())
}

/// Tue : une opacité qui mélange au noir et non à la piste du dessous.
#[test]
fn an_upper_clip_at_half_opacity_mixes_both_tracks() -> TestResult {
    let half = Transform {
        opacity: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("opacity", half)? else {
        return Ok(());
    };
    let [r, g, b] = shot.pixel(STACKED, (160, 120))?;
    assert!((100..=155).contains(&r), "moitié de rouge : {r}");
    assert!((100..=155).contains(&b), "moitié de bleu : {b}");
    assert!(g < 35, "ni vert ni gris : {g}");
    Ok(())
}
