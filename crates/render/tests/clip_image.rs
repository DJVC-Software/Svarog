//! La transformation de l'image d'un clip (SV-396), rendue par un vrai
//! ffmpeg et lue au pixel.
//!
//! Une seconde de blanc pur, 320 × 240 à 25 i/s, posée sur la piste vidéo
//! d'une timeline du même cadre : ce qui n'est pas l'image est le noir du
//! fond, et chaque pixel lu dit sans ambiguïté s'il est dans l'image,
//! hors d'elle, ou entre les deux.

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

/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;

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

/// Le rendu d'une seconde de blanc transformée par `transform`, et le
/// compte de ses trames.
fn rendered(name: &str, transform: Transform) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("clip-image-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &white(&binaries, &dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("blanc absent")?;
    let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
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
    /// La luminance approchée — la moyenne des trois composantes — du
    /// pixel `at` de la trame du milieu.
    fn light(&self, at: (u32, u32)) -> Result<u8, Box<dyn StdError>> {
        let [r, g, b] = common::probe::pixel(&self.binaries, &self.file, FRAME, at)?;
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

/// Assez clair pour être l'image, assez sombre pour être le fond.
fn is_white(light: u8) -> bool {
    light > 235
}
fn is_black(light: u8) -> bool {
    light < 20
}

/// Tue : la transformation oubliée, ou un graphe que ffmpeg refuse.
#[test]
fn a_neutral_clip_fills_the_frame_and_keeps_its_frame_count() -> TestResult {
    let Some(shot) = rendered("neutral", Transform::IDENTITY)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 25);
    for at in [(2, 2), (160, 120), (317, 237)] {
        assert!(is_white(shot.light(at)?), "{at:?}");
    }
    Ok(())
}

/// Tue : un décalage ignoré, de signe inversé, ou compté depuis le coin.
#[test]
fn an_offset_clip_lights_its_shifted_place_and_leaves_the_rest_black() -> TestResult {
    let moved = Transform {
        x: svarog_timeline::Animated::Fixed(Level::new(100)?),
        y: svarog_timeline::Animated::Fixed(Level::new(-60)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("offset", moved)? else {
        return Ok(());
    };
    assert_eq!(shot.frames, 25, "l'épinglage tient après la pose");
    assert!(is_black(shot.light((50, 120))?), "la gauche découverte");
    assert!(is_black(shot.light((200, 220))?), "le bas découvert");
    assert!(is_white(shot.light((200, 100))?), "l'image décalée");
    assert!(
        is_white(shot.light((317, 2))?),
        "le coin haut droit couvert"
    );
    Ok(())
}

/// Tue : l'opacité oubliée, appliquée à la couleur d'un fond qui n'est
/// pas noir, ou lue en entier plutôt qu'en centièmes.
#[test]
fn a_clip_at_half_opacity_is_half_as_bright() -> TestResult {
    let half = Transform {
        opacity: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("opacity", half)? else {
        return Ok(());
    };
    let light = shot.light((160, 120))?;
    assert!((118..=138).contains(&light), "50 % de blanc : {light}");
    Ok(())
}

/// Tue : un recadrage qui coupe et recentre plutôt que de rendre
/// transparent, ou un bord pris pour l'autre.
#[test]
fn a_cropped_edge_turns_black_and_the_image_stays_in_place() -> TestResult {
    let cropped = Transform {
        crop_left: svarog_timeline::Animated::Fixed(Level::new(25)?),
        crop_bottom: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("crop", cropped)? else {
        return Ok(());
    };
    assert!(is_black(shot.light((40, 60))?), "le quart gauche ôté");
    assert!(is_black(shot.light((200, 200))?), "la moitié basse ôtée");
    assert!(is_white(shot.light((90, 60))?), "le reste à sa place");
    assert!(is_white(shot.light((317, 110))?), "le bord droit intact");
    Ok(())
}

/// Tue : une échelle ignorée, ou une image réduite qui ne reste pas
/// centrée.
#[test]
fn a_clip_at_half_scale_leaves_black_corners_around_a_centred_image() -> TestResult {
    let small = Transform {
        scale: svarog_timeline::Animated::Fixed(Level::new(50)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("scale", small)? else {
        return Ok(());
    };
    for at in [(20, 20), (300, 220), (60, 120), (260, 120)] {
        assert!(
            is_black(shot.light(at)?),
            "hors de l'image réduite : {at:?}"
        );
    }
    for at in [(85, 65), (235, 175), (160, 120)] {
        assert!(is_white(shot.light(at)?), "dans l'image réduite : {at:?}");
    }
    Ok(())
}

/// Un quart de tour : l'image de 320 × 240 tient debout en 240 × 320,
/// centrée, et découvre une bande de 40 pixels à gauche et à droite.
///
/// Tue : une rotation ignorée, ou un cadre de sortie qui la rogne.
#[test]
fn a_quarter_turn_stands_the_image_up_in_the_middle_of_the_frame() -> TestResult {
    let turned = Transform {
        rotation: svarog_timeline::Animated::Fixed(Level::new(90)?),
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("rotation", turned)? else {
        return Ok(());
    };
    assert!(is_black(shot.light((20, 120))?), "bande gauche");
    assert!(is_black(shot.light((300, 120))?), "bande droite");
    assert!(is_white(shot.light((60, 2))?), "le haut couvert");
    assert!(is_white(shot.light((160, 120))?), "le centre");
    Ok(())
}
