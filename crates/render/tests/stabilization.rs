//! La stabilisation d'un clip (SV-522), analysée puis rendue par un vrai
//! ffmpeg, et mesurée au repère.
//!
//! La mire : `testsrc2` éteinte en gris sombre, un carré blanc au centre,
//! puis secouée par un `crop` dont l'origine suit deux sinus en `t` —
//! 24 pixels à 3 Hz en largeur, 18 pixels à 2 Hz en hauteur. Le tremblement
//! est connu : le carré, seul blanc de l'image, le suit. Stabilisé, il
//! doit presque tenir en place : on mesure l'écart type de son centre,
//! trame par trame, sur le clip non stabilisé et sur le clip stabilisé.
//!
//! Le clip commence à une seconde dans sa source : l'analyse numérote les
//! trames depuis le début du média, et la transformation doit les lire au
//! même compte, avant `trim` (`compile/steady.rs`).
//!
//! Sans libvidstab, l'épreuve se dit non jouée : ce ffmpeg ne sait pas
//! stabiliser, et le serveur le refuse en clair (`mcp`, SV-522).

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{Detect, FfmpegSteadier, FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, Level, MediaId, Stabilization, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La taille de la mire, une fois secouée.
const SIZE: (usize, usize) = (640, 360);

/// Le seuil du repère : seul le carré blanc le passe.
const MARK: u8 = 235;

/// Écrit quatre secondes de mire secouée dans `dir`.
fn shaken(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("secouee.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
    ]);
    command.arg(concat!(
        "testsrc2=size=704x416:rate=25:duration=4,hue=s=0,lutyuv=y=16+val*0.6,",
        "drawbox=x=332:y=188:w=40:h=40:color=white:t=fill,",
        "crop=w=640:h=360:x=32+24*sin(2*PI*3*t):y=28+18*sin(2*PI*2*t+1)"
    ));
    command
        .args(["-c:v", "ffv1", "-pix_fmt", "yuv420p"])
        .arg(&file);
    run(command, "mire secouée")?;
    Ok(file)
}

/// La mire importée, et son identifiant.
fn imported(
    binaries: &FfmpegBinaries,
    file: &Path,
) -> Result<(MediaIndex, MediaId), Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let id = index.import(&prober, &mut ids, file)?;
    Ok((index, id))
}

/// La timeline d'un clip de la mire, de la seconde 1 à 4, sous `steady`.
fn montage(
    index: &MediaIndex,
    id: MediaId,
    steady: Stabilization,
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let (width, height) = (u32::try_from(SIZE.0)?, u32::try_from(SIZE.1)?);
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (width, height))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(id).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(3, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.stabilization = steady;
    timeline.add_clip(video, clip)?;
    Ok(timeline)
}

/// Stabilisé, à la force 8, sans zoom : le repère garde sa taille.
fn steadied() -> Result<Stabilization, Box<dyn StdError>> {
    Ok(Stabilization {
        enabled: true,
        shakiness: Level::new(8)?,
        zoom: false,
        ..Stabilization::OFF
    })
}

/// L'analyse de la mire par l'adaptateur, et combien d'avancées il a
/// dites ; `None` sans libvidstab.
fn analysis(
    binaries: &FfmpegBinaries,
    (file, duration): (&Path, Timecode),
    dir: &Path,
) -> Result<Option<(PathBuf, usize)>, Box<dyn StdError>> {
    let steadier = FfmpegSteadier::new(binaries);
    if !steadier.detects() {
        eprintln!("stabilisation : ce ffmpeg n'a pas libvidstab, non jouée");
        return Ok(None);
    }
    let detect = Detect {
        source: file.to_path_buf(),
        duration,
        shakiness: 8,
        output: dir.join("mire.trf"),
    };
    let told = std::cell::Cell::new(0);
    common::runtime()?.block_on(steadier.detect(&detect, |_| told.set(told.get() + 1)))?;
    Ok(Some((detect.output, told.get())))
}

/// L'écart type du centre du repère, en pixels, sur `[x, y]`, trame par
/// trame de `file`, les douze premières et dernières trames laissées : le
/// lissage y manque de voisines.
fn wobble(binaries: &FfmpegBinaries, file: &Path) -> Result<(f64, f64), Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command
        .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
        .arg(file);
    command.args(["-f", "rawvideo", "-pix_fmt", "gray", "-"]);
    let read = command.stdin(Stdio::null()).output()?;
    if !read.status.success() {
        return Err(String::from_utf8_lossy(&read.stderr).into_owned().into());
    }
    let frame = SIZE.0 * SIZE.1;
    let centers: Vec<(f64, f64)> = read.stdout.chunks_exact(frame).filter_map(center).collect();
    let kept = centers
        .get(12..centers.len().saturating_sub(12))
        .ok_or("trop peu de trames")?;
    Ok((
        spread(kept.iter().map(|c| c.0)),
        spread(kept.iter().map(|c| c.1)),
    ))
}

/// Le centre des pixels du repère d'une trame, s'il s'y voit.
fn center(frame: &[u8]) -> Option<(f64, f64)> {
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for (at, _) in frame.iter().enumerate().filter(|(_, v)| **v > MARK) {
        sx += f64::from(u32::try_from(at % SIZE.0).ok()?);
        sy += f64::from(u32::try_from(at / SIZE.0).ok()?);
        n += 1.0;
    }
    (n > 0.0).then(|| (sx / n, sy / n))
}

/// L'écart type de `values`.
fn spread(values: impl Iterator<Item = f64> + Clone) -> f64 {
    let n = values.clone().count().max(1);
    let n = f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    let mean = values.clone().sum::<f64>() / n;
    (values.map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

/// Le rendu sans perte de `timeline` sur `index`.
fn rendered(
    binaries: &FfmpegBinaries,
    (timeline, index): (&Timeline, &MediaIndex),
    dir: &Path,
    name: &str,
) -> Result<PathBuf, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let graph = compile(timeline, common::assets(index, &fonts), None, None)?;
    graph.validate()?;
    common::render_lossless(binaries, &graph, dir, name)
}

#[test]
fn a_shaken_clip_holds_its_mark_still_once_stabilized() -> TestResult {
    let Some(binaries) = common::ffmpeg("stabilisation")? else {
        return Ok(());
    };
    let dir = temp_dir("stabilisation")?;
    let file = shaken(&binaries, &dir)?;
    let (index, id) = imported(&binaries, &file)?;
    let duration = index.entry(id).ok_or("entrée absente")?.info.duration;
    let Some((transforms, told)) = analysis(&binaries, (&file, duration), &dir)? else {
        return Ok(());
    };
    assert!(told > 0, "l'analyse dit son avancée");
    let timeline = montage(&index, id, steadied()?)?;
    let raw = rendered(&binaries, (&timeline, &index), &dir, "brut")?;
    let index = index.with_steadied((id, 8), transforms.to_str().ok_or("chemin")?.to_owned());
    let steady = rendered(&binaries, (&timeline, &index), &dir, "stable")?;
    let (before, after) = (wobble(&binaries, &raw)?, wobble(&binaries, &steady)?);
    eprintln!("repère : écart type {before:.2?} px brut, {after:.2?} px stabilisé");
    let (shake, rest) = (before.0.hypot(before.1), after.0.hypot(after.1));
    assert!(shake > 10.0, "la mire tremble : {shake:.2} px");
    assert!(
        rest < shake / 3.0,
        "le repère tient : {rest:.2} px contre {shake:.2} px"
    );
    Ok(())
}

#[test]
fn a_stabilized_clip_without_its_analysis_is_rendered_as_it_is() -> TestResult {
    let Some(binaries) = common::ffmpeg("stabilisation sans analyse")? else {
        return Ok(());
    };
    let dir = temp_dir("stabilisation-attente")?;
    let (index, id) = imported(&binaries, &shaken(&binaries, &dir)?)?;
    let fonts = FontIndex::default();
    let waiting = compile(
        &montage(&index, id, steadied()?)?,
        common::assets(&index, &fonts),
        None,
        None,
    )?;
    let plain = compile(
        &montage(&index, id, Stabilization::OFF)?,
        common::assets(&index, &fonts),
        None,
        None,
    )?;
    assert_eq!(waiting.to_string(), plain.to_string());
    let index = index.with_steadied((id, 8), "mire.trf".to_owned());
    let ready = compile(
        &montage(&index, id, steadied()?)?,
        common::assets(&index, &fonts),
        None,
        None,
    )?;
    let text = ready.to_string();
    assert!(
        text.starts_with(
            "[0:v:0]vidstabtransform=input=mire.trf:smoothing=15:crop=black:optzoom=0["
        ),
        "la transformation lit le flux du fichier, avant trim : {text}"
    );
    Ok(())
}
