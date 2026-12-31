//! Une transformation animée par des images clés (SV-422), rendue par un
//! vrai ffmpeg et lue au pixel, trame par trame.
//!
//! Une seconde de blanc pur, 320 × 240 à 25 i/s, sur le fond noir d'une
//! timeline du même cadre ; chaque réglage animé va de sa première valeur,
//! à la trame 0, à sa dernière, à la trame 24 (24/25 s).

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
    Animated, Clip, Ease, FrameRate, IdGen, Keyframe, Keys, Level, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, Transform,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La dernière trame de la seconde.
const LAST: usize = 24;

/// Écrit deux secondes de blanc pur dans `dir`.
fn white(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("white.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "color=c=white:size=320x240:rate=25"]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv420p"]);
    command.arg(&file);
    run(command, "média blanc")?;
    Ok(file)
}

/// De `from` à la trame 0 à `to` à la trame 24, linéaire.
fn ramp<const MIN: i32, const MAX: i32>(
    from: i32,
    to: i32,
) -> Result<Animated<MIN, MAX>, Box<dyn StdError>> {
    let key = |at, value| -> Result<Keyframe<MIN, MAX>, Box<dyn StdError>> {
        Ok(Keyframe {
            at,
            value: Level::new(value)?,
            ease: Ease::Linear,
        })
    };
    let keys = vec![key(Timecode::ZERO, from)?, key(Timecode::new(24, 25)?, to)?];
    Ok(Animated::Keyed {
        keys: Keys::new(keys)?,
    })
}

/// Le rendu d'une seconde de blanc transformée par `transform`.
fn rendered(name: &str, transform: Transform) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-motion-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &white(&binaries, &dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("blanc absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.transform = transform;
    timeline.add_clip(video, clip)?;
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
    /// La luminance approchée du pixel `at` de la trame `frame`.
    fn light(&self, frame: usize, at: (u32, u32)) -> Result<u8, Box<dyn StdError>> {
        let [r, g, b] = common::probe::pixel(&self.binaries, &self.file, frame, at)?;
        let sum = u16::from(r) + u16::from(g) + u16::from(b);
        Ok(u8::try_from(sum / 3)?)
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn is_white(light: u8) -> bool {
    light > 235
}
fn is_black(light: u8) -> bool {
    light < 20
}

/// Tue : une position figée à sa première image clé, ou comptée depuis
/// la fin du clip.
#[test]
fn a_moving_clip_is_centred_at_its_first_key_and_shifted_at_its_last() -> TestResult {
    let moving = Transform {
        x: ramp(0, 160)?,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("position", moving)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 25, "l'épinglage tient sous l'animation");
    assert!(is_white(shot.light(0, (2, 120))?), "trame 0 : centrée");
    assert!(is_white(shot.light(0, (317, 120))?));
    assert!(
        is_black(shot.light(LAST, (100, 120))?),
        "fin : la gauche découverte"
    );
    assert!(
        is_white(shot.light(LAST, (200, 120))?),
        "fin : l'image décalée de 160"
    );
    assert!(
        is_black(shot.light(12, (40, 120))?),
        "milieu : décalée de 80"
    );
    assert!(is_white(shot.light(12, (120, 120))?));
    Ok(())
}

/// Tue : une opacité qui ne relit pas le temps, ou inversée.
#[test]
fn an_opacity_ramp_rises_from_black_to_white() -> TestResult {
    let fading = Transform {
        opacity: ramp(0, 100)?,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("opacity", fading)? else {
        return Ok(());
    };
    assert!(is_black(shot.light(0, (160, 120))?), "0 % : le fond");
    let middle = shot.light(12, (160, 120))?;
    assert!((110..=145).contains(&middle), "50 % : {middle}");
    assert!(is_white(shot.light(LAST, (160, 120))?), "100 % : l'image");
    Ok(())
}

/// Tue : une échelle figée, ou un cadre de sortie qui ne suit pas la
/// taille de chaque trame.
#[test]
fn a_growing_clip_leaves_its_corners_black_then_fills_the_frame() -> TestResult {
    let growing = Transform {
        scale: ramp(50, 100)?,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("scale", growing)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 25);
    assert!(is_black(shot.light(0, (10, 10))?), "50 % : coins noirs");
    assert!(is_white(shot.light(0, (160, 120))?), "50 % : centre blanc");
    assert!(
        is_white(shot.light(0, (230, 170))?),
        "50 % : bord de l'image"
    );
    assert!(
        is_black(shot.light(0, (250, 190))?),
        "50 % : hors de l'image"
    );
    assert!(is_white(shot.light(LAST, (10, 10))?), "100 % : plein cadre");
    Ok(())
}

/// Tue : une rotation dont le cadre ne contient pas le quart de tour, ou
/// un recadrage animé qui ne relit pas le temps.
#[test]
fn a_turning_and_cropping_clip_ends_a_quarter_turned_and_half_cropped() -> TestResult {
    let turning = Transform {
        rotation: ramp(0, 90)?,
        crop_left: ramp(0, 50)?,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("turn", turning)? else {
        return Ok(());
    };
    assert!(is_white(shot.light(0, (2, 2))?), "trame 0 : plein cadre");
    assert!(is_white(shot.light(0, (317, 237))?));
    assert!(
        is_black(shot.light(LAST, (20, 120))?),
        "fin : debout, bandes latérales"
    );
    // Le bord gauche de l'image est monté en haut par le quart de tour.
    assert!(
        is_black(shot.light(LAST, (160, 60))?),
        "fin : la moitié ôtée"
    );
    assert!(
        is_white(shot.light(LAST, (160, 200))?),
        "fin : la moitié gardée"
    );
    Ok(())
}
