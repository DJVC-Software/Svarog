//! Les modes de fusion d'un clip (SV-521), rendus par un vrai ffmpeg et
//! lus au pixel.
//!
//! Sur « V1 », deux secondes d'une mire RGB en deux moitiés : à gauche
//! `(40, 80, 120)`, à droite `(220, 180, 160)`. Sur « V2 », une image
//! unie `(200, 100, 60)`, posée en clips de quatre trames, un par mode.
//! Chaque couche donne ainsi six couples (dessous, dessus), de part et
//! d'autre du milieu, et chaque valeur attendue se calcule par la formule
//! du mode, sur des couleurs de 0 à 1 : jamais lue d'un rendu.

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
    Animated, Blend, Clip, FrameRate, IdGen, Level, MediaId, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, Transform,
};

mod common;

use common::{Encoded, run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La mire du dessous, à gauche puis à droite du milieu.
const BELOW: [[u8; 3]; 2] = [[40, 80, 120], [220, 180, 160]];
/// L'image du dessus.
const ABOVE: [u8; 3] = [200, 100, 60];
/// Un point de chaque moitié.
const POINTS: [(u32, u32); 2] = [(40, 120), (280, 120)];
/// Trames de chaque clip du dessus.
const SPAN: i64 = 4;
/// L'écart permis : ffmpeg calcule en entiers et tronque chaque division,
/// une fois pour la plupart des modes, trois fois pour la lumière douce
/// (`libavfilter/blend_modes.c`), qui perd jusqu'à trois unités.
fn slack(mode: Blend) -> f64 {
    if mode == Blend::SoftLight { 4.0 } else { 2.0 }
}

/// La couleur que `mode` donne de `b` sous `s`, de 0 à 1 : les formules
/// de la norme de composition du W3C, la lumière douce en « Pegtop ».
fn expected(mode: Blend, b: f64, s: f64) -> f64 {
    match mode {
        Blend::Normal => s,
        Blend::Multiply => b * s,
        Blend::Screen => b + s - b * s,
        Blend::Overlay if b < 0.5 => 2.0 * b * s,
        Blend::Overlay => 1.0 - 2.0 * (1.0 - b) * (1.0 - s),
        Blend::Lighten => b.max(s),
        Blend::Darken => b.min(s),
        Blend::Difference => (b - s).abs(),
        Blend::SoftLight => (1.0 - 2.0 * s) * b * b + 2.0 * s * b,
    }
}

/// Ce que `mode` à `opacity` centièmes donne de `below` sous [`ABOVE`].
fn mixed(mode: Blend, opacity: f64, below: [u8; 3]) -> [f64; 3] {
    [0, 1, 2].map(|channel| {
        let b = f64::from(below[channel]) / 255.0;
        let s = f64::from(ABOVE[channel]) / 255.0;
        255.0 * (b + (expected(mode, b, s) - b) * opacity / 100.0)
    })
}

/// Vrai si `seen` est `wanted` à l'écart permis à `mode` près, sur
/// chaque couche.
fn close(mode: Blend, seen: [u8; 3], wanted: [f64; 3]) -> bool {
    seen.iter()
        .zip(wanted)
        .all(|(&got, want)| (f64::from(got) - want).abs() <= slack(mode))
}

/// Écrit dans `dir` une seconde de `source`, sans perte, en RGB.
fn still(
    binaries: &FfmpegBinaries,
    dir: &Path,
    (name, source): (&str, &str),
) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join(format!("{name}.mkv"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", source]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "gbrp"]);
    command.arg(&file);
    run(command, "mire")?;
    Ok(file)
}

/// Un rendu écrit en RGB sans perte, et son dossier à effacer.
struct Rendered {
    binaries: FfmpegBinaries,
    file: PathBuf,
    dir: PathBuf,
}

impl Rendered {
    /// Le pixel `at` de la trame `frame`.
    fn pixel(&self, frame: i64, at: (u32, u32)) -> Result<[u8; 3], Box<dyn StdError>> {
        common::probe::pixel(&self.binaries, &self.file, usize::try_from(frame)?, at)
    }
}

impl Drop for Rendered {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// La mire sous une suite de clips du dessus, chacun de [`SPAN`] trames
/// depuis 0, transformé par `transforms`.
fn rendered(name: &str, transforms: &[Transform]) -> Result<Option<Rendered>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("blend-{name}"))?;
    let below = "color=c=0x285078:size=320x240:rate=25,format=gbrp,\
                 drawbox=x=160:y=0:w=160:h=240:color=0xDCB4A0:t=fill";
    let above = "color=c=0xC8643C:size=320x240:rate=25,format=gbrp";
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let mut import = |file: PathBuf| index.import(&prober, &mut ids, &file);
    let under = import(still(&binaries, &dir, ("below", below))?)?;
    let over = import(still(&binaries, &dir, ("above", above))?)?;
    let timeline = stacked(&index, (under, over), transforms)?;
    let fonts = FontIndex::default();
    let graph = compile(&timeline, common::assets(&index, &fonts), None, None)?;
    graph.validate()?;
    let args = &["-c:v", "ffv1", "-pix_fmt", "gbrp", "-c:a", "pcm_s16le"];
    let encoded = Encoded {
        dir: &dir,
        name,
        args,
        extension: "mkv",
    };
    let file = common::launch(&binaries, &graph, encoded)?;
    Ok(Some(Rendered {
        binaries,
        file,
        dir,
    }))
}

/// `under` deux secondes sur V1, et sur V2 un clip de `over` par
/// transformation de `transforms`, chacun de [`SPAN`] trames depuis 0.
fn stacked(
    index: &MediaIndex,
    (under, over): (MediaId, MediaId),
    transforms: &[Transform],
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let mut timeline = Timeline::new(TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?);
    let low = timeline.add_track(TrackKind::Video, "V1")?;
    let high = timeline.add_track(TrackKind::Video, "V2")?;
    let media = index.media_ref(under).ok_or("média absent")?;
    let whole = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, whole, Timecode::ZERO)?;
    timeline.add_clip(low, clip)?;
    let media = index.media_ref(over).ok_or("média absent")?;
    let length = Timecode::from_frames(SPAN, FrameRate::FPS_25)?;
    let span = TimeRange::new(Timecode::ZERO, length)?;
    for (rank, transform) in (0..).zip(transforms) {
        let at = Timecode::from_frames(rank * SPAN, FrameRate::FPS_25)?;
        let mut clip = Clip::new(timeline.fresh()?, &media, span, at)?;
        clip.transform = transform.clone();
        timeline.add_clip(high, clip)?;
    }
    Ok(timeline)
}

/// Un clip de chaque mode, opaque.
fn each_mode() -> Vec<Transform> {
    Blend::ALL
        .iter()
        .map(|&blend| Transform {
            blend,
            ..Transform::IDENTITY
        })
        .collect()
}

/// Tue : un mode mal nommé chez `blend`, les entrées de `blend` dans
/// l'autre ordre (la superposition et la lumière douce changeraient de
/// base), un alpha du clip perdu, une conversion YUV qui déplace les
/// couleurs.
#[test]
fn each_mode_gives_the_colours_its_formula_computes() -> TestResult {
    let Some(shot) = rendered("modes", &each_mode())? else {
        return Ok(());
    };
    for (rank, mode) in (0..).zip(Blend::ALL) {
        for (at, below) in POINTS.into_iter().zip(BELOW) {
            let seen = shot.pixel(rank * SPAN + 1, at)?;
            let wanted = mixed(mode, 100.0, below);
            assert!(
                close(mode, seen, wanted),
                "{mode:?} sur {below:?} : {seen:?}, attendu {wanted:?}"
            );
        }
    }
    Ok(())
}

/// Tue : un mode qui commence ou finit une trame à côté de son clip,
/// des trames comptées depuis la timeline au lieu du rendu.
#[test]
fn a_mode_holds_from_the_first_to_the_last_frame_of_its_clip() -> TestResult {
    let Some(shot) = rendered("frames", &each_mode())? else {
        return Ok(());
    };
    for (rank, mode) in (0..).zip(Blend::ALL) {
        let wanted = mixed(mode, 100.0, BELOW[1]);
        for frame in [rank * SPAN, rank * SPAN + SPAN - 1] {
            let seen = shot.pixel(frame, POINTS[1])?;
            assert!(
                close(mode, seen, wanted),
                "{mode:?}, trame {frame} : {seen:?}, attendu {wanted:?}"
            );
        }
    }
    let after = shot.pixel(SPAN * 8, POINTS[1])?;
    assert!(
        close(Blend::Normal, after, BELOW[1].map(f64::from)),
        "après les clips : {after:?}"
    );
    Ok(())
}

/// Tue : une opacité ignorée par le mode, ou appliquée deux fois.
#[test]
fn the_opacity_doses_the_mix_between_below_and_the_mode() -> TestResult {
    let half = Transform {
        opacity: Animated::Fixed(Level::new(50)?),
        blend: Blend::Screen,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("opacity", &[half])? else {
        return Ok(());
    };
    for (at, below) in POINTS.into_iter().zip(BELOW) {
        let seen = shot.pixel(1, at)?;
        let wanted = mixed(Blend::Screen, 50.0, below);
        assert!(
            close(Blend::Screen, seen, wanted),
            "écran à 50 % sur {below:?} : {seen:?}, attendu {wanted:?}"
        );
    }
    Ok(())
}

/// Tue : une part recadrée, donc transparente, fondue quand même.
#[test]
fn a_cropped_part_of_the_clip_leaves_below_untouched() -> TestResult {
    let cropped = Transform {
        crop_left: Animated::Fixed(Level::new(50)?),
        blend: Blend::Multiply,
        ..Transform::IDENTITY
    };
    let Some(shot) = rendered("crop", &[cropped])? else {
        return Ok(());
    };
    let left = shot.pixel(1, POINTS[0])?;
    assert!(
        close(Blend::Normal, left, BELOW[0].map(f64::from)),
        "recadré : {left:?}"
    );
    let right = shot.pixel(1, POINTS[1])?;
    let wanted = mixed(Blend::Multiply, 100.0, BELOW[1]);
    assert!(
        close(Blend::Multiply, right, wanted),
        "gardé : {right:?}, attendu {wanted:?}"
    );
    Ok(())
}
