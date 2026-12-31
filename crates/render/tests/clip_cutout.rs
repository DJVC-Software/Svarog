//! L'incrustation et le masque d'un clip (SV-447), rendus par un vrai
//! ffmpeg et lus au pixel.
//!
//! Sur « V1 », une seconde de bleu pur ; sur « V2 », au même instant, un
//! fond rouge pur portant au centre un carré vert pur de 120 × 120,
//! 320 × 240 à 25 i/s. Chaque pixel lu dit sans ambiguïté s'il vient du
//! dessus (rouge ou vert) ou du dessous (bleu).

// Les mesures se disent au lecteur du journal de test.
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
    Clip, FrameRate, IdGen, Key, Mask, MediaId, Shape, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, VideoEffects,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;

/// Écrit une seconde de `source` (un graphe `lavfi`) dans `dir/name.mkv`.
fn written(
    binaries: &FfmpegBinaries,
    dir: &Path,
    (name, source): (&str, &str),
) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join(format!("{name}.mkv"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", source]);
    command.args(["-t", "1", "-c:v", "ffv1", "-pix_fmt", "gbrp"]);
    command.arg(&file);
    run(command, name)?;
    Ok(file)
}

/// Un clip d'une seconde de `media`, posé à 0.
fn lay(
    timeline: &mut Timeline,
    index: &MediaIndex,
    media: MediaId,
) -> Result<Clip, Box<dyn StdError>> {
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    Ok(Clip::new(
        timeline.fresh()?,
        &media,
        source,
        Timecode::ZERO,
    )?)
}

/// Le rendu du bleu sous le carré vert sur rouge passé par `effects`.
fn rendered(name: &str, effects: VideoEffects) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("cutout-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let blue = ("bleu", "color=c=blue:size=320x240:rate=25");
    let square =
        "color=c=red:size=320x240:rate=25,drawbox=x=100:y=60:w=120:h=120:color=0x00ff00:t=fill";
    let blue = index.import(&prober, &mut ids, &written(&binaries, &dir, blue)?)?;
    let square = index.import(
        &prober,
        &mut ids,
        &written(&binaries, &dir, ("carre", square))?,
    )?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let below = timeline.add_track(TrackKind::Video, "V1")?;
    let above = timeline.add_track(TrackKind::Video, "V2")?;
    let clip = lay(&mut timeline, &index, blue)?;
    timeline.add_clip(below, clip)?;
    let mut clip = lay(&mut timeline, &index, square)?;
    clip.video_effects = effects;
    timeline.add_clip(above, clip)?;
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
    /// Le pixel `at` de la trame lue, en RGB.
    fn pixel(&self, at: (u32, u32)) -> Result<[u8; 3], Box<dyn StdError>> {
        common::probe::pixel(&self.binaries, &self.file, FRAME, at)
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
fn is_green([r, g, b]: [u8; 3]) -> bool {
    g > 220 && r < 35 && b < 35
}
fn is_blue([r, g, b]: [u8; 3]) -> bool {
    b > 220 && r < 35 && g < 35
}

/// Le vert part et laisse voir le bleu du dessous ; le rouge reste.
///
/// Tue : un alpha perdu en chemin (`vignette` le jette), une incrustation
/// posée sur la piste et non sur le clip, ou un fond resté opaque.
#[test]
fn a_green_square_keyed_out_shows_the_track_below() -> TestResult {
    let keyed = VideoEffects {
        key: Some(Key::of("#00ff00".parse()?)),
        ..VideoEffects::NEUTRAL
    };
    let Some(shot) = rendered("key", keyed)? else {
        return Ok(());
    };
    for at in [(160, 120), (110, 70), (209, 169)] {
        let inside = shot.pixel(at)?;
        eprintln!("incrustation : carré {at:?} → {inside:?}");
        assert!(is_blue(inside), "le carré laisse voir V1 : {inside:?}");
    }
    for at in [(20, 20), (300, 220), (60, 120)] {
        let around = shot.pixel(at)?;
        assert!(is_red(around), "le fond rouge reste : {around:?}");
    }
    Ok(())
}

/// Hors d'une ellipse centrée de la moitié de l'image, le bleu du
/// dessous ; dedans, l'image du clip.
///
/// Tue : un masque inversé, appliqué au cadre plutôt qu'au clip, ou dont
/// le dehors devient noir.
#[test]
fn outside_an_ellipse_mask_the_pixels_come_from_the_track_below() -> TestResult {
    let masked = VideoEffects {
        mask: Some(Mask::centered(Shape::Ellipse)),
        ..VideoEffects::NEUTRAL
    };
    let Some(shot) = rendered("ellipse", masked)? else {
        return Ok(());
    };
    // (85, 65) et (235, 175) sont dans les coins du rectangle
    // [80, 240) × [60, 180) qui porte l'ellipse, et hors d'elle.
    for at in [(20, 20), (300, 220), (85, 65), (235, 175)] {
        let outside = shot.pixel(at)?;
        eprintln!("masque : dehors {at:?} → {outside:?}");
        assert!(is_blue(outside), "hors de l'ellipse : {outside:?}");
    }
    let center = shot.pixel((160, 120))?;
    assert!(is_green(center), "le centre du clip : {center:?}");
    let inside = shot.pixel((90, 120))?;
    assert!(is_red(inside), "dans l'ellipse, le fond rouge : {inside:?}");
    Ok(())
}
