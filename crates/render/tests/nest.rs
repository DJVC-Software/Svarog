//! Un bloc imbriqué (SV-525, ADR 0023), pré-rendu puis monté, contre le
//! même montage sans bloc : rendus par un vrai ffmpeg, comparés trame
//! par trame.
//!
//! Sur « V1 », deux secondes d'un fond uni. Sur « V2 », une seconde d'une
//! mire ; sur « V3 », de 0,2 s à 1,2 s, une image unie à un carré,
//! recadrée d'un quart de chaque côté : le bloc fait de V2 et V3 a donc
//! des parts vides — hors de la part recadrée, et après la fin de V2 —,
//! où le fond doit se voir. Le contenu est rendu
//! en FFV1 BGRA, la piste du fond du bloc sur du transparent, puis cité
//! par un clip sur V2.

// Un rendu non joué se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex, Produced};
use svarog_render::{FontIndex, Mixing, Shot, compile, compile_shot};
use svarog_timeline::{
    Animated, Clip, ClipId, FrameRate, IdGen, Level, MediaId, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, Transform,
};

mod common;

use common::{Encoded, run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les trames où V3 est posé sur V2, dans le bloc : `[5, 25)`.
///
/// **Là seulement, le montage sans bloc et le bloc ne composent pas dans
/// le même ordre**, et l'écart n'est pas nul. Sans bloc, V3 se pose sur
/// V1 et V2 déjà composés en 4:2:0 — le `yuv420` par défaut d'`overlay`
/// entre deux pistes du fond — ; dans le bloc, V2 et V3 se composent en
/// RGB, puis le tout passe une fois en 4:2:0 sur V1. Mesuré sur ffmpeg 9 :
/// 0,11 sur 255 d'écart moyen par trame, 27 au plus, sur les seuls bords
/// de la part recadrée, où la chrominance sous-échantillonnée change. Une
/// trame décalée, un fond caché ou une part déplacée donnent des dizaines.
/// Partout ailleurs, une seule couche est composée, et l'écart est nul.
const OVERLAID: (usize, usize) = (5, 25);

/// Le cadre des rendus, petit : 50 trames de 320 × 240 en RGB.
const SIZE: (u32, u32) = (320, 240);

fn settings() -> Result<TimelineSettings, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    Ok(TimelineSettings::new(base, FrameRate::FPS_25, SIZE)?)
}

fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Deux secondes de `source`, sans perte, en RGB, dans `dir`.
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

/// Le montage sans bloc, et les clips de V2 et V3.
fn flat(
    index: &MediaIndex,
    media: [MediaId; 3],
) -> Result<(Timeline, [ClipId; 2]), Box<dyn StdError>> {
    let mut timeline = Timeline::new(settings()?);
    let tracks = [
        timeline.add_track(TrackKind::Video, "V1")?,
        timeline.add_track(TrackKind::Video, "V2")?,
        timeline.add_track(TrackKind::Video, "V3")?,
    ];
    let spans = [
        (0, seconds(2, 1)?),
        (0, seconds(1, 1)?),
        (1, seconds(1, 1)?),
    ];
    let mut ids = Vec::new();
    for ((track, media), (quarter, length)) in tracks.into_iter().zip(media).zip(spans) {
        let reference = index.media_ref(media).ok_or("média absent")?;
        let source = TimeRange::new(Timecode::ZERO, length)?;
        let mut clip = Clip::new(timeline.fresh()?, &reference, source, seconds(quarter, 5)?)?;
        if track == tracks[2] {
            clip.transform = Transform {
                crop_left: Animated::Fixed(Level::new(25)?),
                crop_right: Animated::Fixed(Level::new(25)?),
                crop_top: Animated::Fixed(Level::new(25)?),
                crop_bottom: Animated::Fixed(Level::new(25)?),
                ..Transform::IDENTITY
            };
        }
        ids.push(clip.id);
        timeline.add_clip(track, clip)?;
    }
    Ok((timeline, [ids[1], ids[2]]))
}

/// Ce qui se rend d'un poste : ffmpeg, la sonde, un dossier.
struct Bench {
    binaries: FfmpegBinaries,
    prober: FfprobeProber,
    dir: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
        if std::env::var_os("KEEP").is_none() {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

impl Bench {
    /// `timeline` rendue sous `name`, en RGB sans perte ; `clear` garde
    /// l'alpha, en BGRA, comme le pré-rendu d'un bloc.
    fn render(
        &self,
        timeline: &Timeline,
        index: &MediaIndex,
        (name, clear): (&str, bool),
    ) -> Result<PathBuf, Box<dyn StdError>> {
        let fonts = FontIndex::default();
        let assets = common::assets(index, &fonts);
        let graph = if clear {
            let shot = Shot {
                range: None,
                burn_in: None,
                mixing: Mixing::Heard,
                audition: false,
                clear: true,
            };
            compile_shot(timeline, assets, shot)?
        } else {
            compile(timeline, assets, None, None)?
        };
        graph.validate()?;
        let pixels = if clear { "bgra" } else { "gbrp" };
        let args = &["-c:v", "ffv1", "-pix_fmt", pixels, "-c:a", "pcm_s16le"];
        let encoded = Encoded {
            dir: &self.dir,
            name,
            args,
            extension: "mkv",
        };
        common::launch(&self.binaries, &graph, encoded)
    }

    /// Les trames de `file`, en RGB brut.
    fn frames(&self, file: &Path) -> Result<Vec<Vec<u8>>, Box<dyn StdError>> {
        let mut command = Command::new(self.binaries.ffmpeg());
        command
            .args(["-hide_banner", "-nostdin", "-v", "error"])
            .arg("-i")
            .arg(file);
        command.args(["-map", "0:v", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
        let output = command.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
        }
        let frame = usize::try_from(SIZE.0 * SIZE.1 * 3)?;
        Ok(output.stdout.chunks(frame).map(<[u8]>::to_vec).collect())
    }
}

/// L'écart moyen d'une couche entre deux trames, sur 255.
#[expect(
    clippy::cast_precision_loss,
    reason = "une mesure affichée, pas un temps"
)]
fn mean_gap(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.len().max(1) as f64
}

/// Le plus grand écart d'une couche entre deux trames.
fn largest_gap(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

/// Les trois sources, sans perte, importées dans `index`.
const SOURCES: [(&str, &str); 3] = [
    (
        "ground",
        "color=c=0x285078:size=320x240:rate=25,format=gbrp",
    ),
    ("low", "testsrc2=size=320x240:rate=25,format=gbrp"),
    (
        "high",
        "color=c=0xC8643C:size=320x240:rate=25,format=gbrp,\
         drawbox=x=40:y=40:w=80:h=60:color=0x20E040:t=fill",
    ),
];

/// Le montage avec le bloc : imbriqué, son contenu pré-rendu et adopté
/// par `index`, puis rendu ; ses trames.
fn through_a_block(
    bench: &Bench,
    (index, ids): (&mut MediaIndex, &mut IdGen),
    media: [MediaId; 3],
) -> Result<Vec<Vec<u8>>, Box<dyn StdError>> {
    let (mut nested, clips) = flat(index, media)?;
    let plan = nested.nest_plan(&clips)?;
    let block = index.pose_nest(ids, plan.nest().clone(), FrameRate::FPS_25)?;
    let content = plan.nest().timeline(settings()?)?;
    let started = Instant::now();
    let path = bench.render(&content, index, ("content", true))?;
    eprintln!("pré-rendu du bloc : {:?}", started.elapsed());
    let key = index.nest_key(block, settings()?).ok_or("sans clé")?;
    let rendered = Produced {
        path: &path,
        key: &key,
    };
    index.adopt_nest(&bench.prober, block, rendered)?;
    let cited = index.media_ref(block).ok_or("bloc absent")?;
    nested.nest(&plan, &cited)?;
    bench.frames(&bench.render(&nested, index, ("nested", false))?)
}

/// Tue : un bloc rendu sur du noir (le fond caché), un contenu décalé
/// d'une trame, un bloc plus court ou plus long que ses clips, une part
/// recadrée au mauvais endroit, une conversion de couleur qui déplace les
/// valeurs.
#[test]
fn a_nested_block_renders_like_the_clips_it_holds() -> TestResult {
    let Some(binaries) = common::ffmpeg("nest")? else {
        return Ok(());
    };
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let bench = Bench {
        binaries,
        prober,
        dir: temp_dir("nest")?,
    };
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let mut media = Vec::new();
    for source in SOURCES {
        let file = still(&bench.binaries, &bench.dir, source)?;
        media.push(index.import(&bench.prober, &mut ids, &file)?);
    }
    let media: [MediaId; 3] = media.try_into().map_err(|_| "trois médias")?;
    let (reference, _) = flat(&index, media)?;
    let wanted = bench.frames(&bench.render(&reference, &index, ("flat", false))?)?;
    let seen = through_a_block(&bench, (&mut index, &mut ids), media)?;
    assert_eq!(seen.len(), wanted.len(), "autant de trames");
    assert_eq!(seen.len(), 50);
    for (rank, (got, want)) in seen.iter().zip(&wanted).enumerate() {
        if (OVERLAID.0..OVERLAID.1).contains(&rank) {
            let gap = mean_gap(got, want);
            assert!(gap < 0.2, "trame {rank} : écart moyen {gap:.3}");
        } else {
            assert_eq!(largest_gap(got, want), 0, "trame {rank}");
        }
    }
    Ok(())
}
