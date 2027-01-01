//! Le rendu d'une mire de six plages sous un effet du paquet
//! « Étalonnage », et la lecture de la couleur de chaque plage.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;
use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{Assets, EffectBook, EffectDef, FontIndex, compile};
use svarog_timeline::{
    Clip, EffectToken, EffectValue, ExtensionEffect, FrameRate, IdGen, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind,
};

use crate::common::{self, Encoded, run, temp_dir};

/// Le manifeste que le dépôt livre.
const MANIFEST: &str = include_str!("../../../../examples/extensions/etalonnage/extension.toml");

/// Six plages de 80 pixels : noir, gris sombre, gris moyen, gris clair,
/// blanc, et un brun terne pour la vibrance.
const PATCHES: [&str; 6] = [
    "black", "0x404040", "0x808080", "0xC0C0C0", "white", "0x8A7560",
];
const WIDTH: u32 = 480;
const HEIGHT: u32 = 96;
/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;

/// La couleur de chaque plage, dans l'ordre de [`PATCHES`].
pub type Patches = [[u8; 3]; 6];

#[derive(Deserialize)]
struct Manifest {
    effects: Vec<EffectDef>,
}

/// Les effets du manifeste, jugés comme au chargement d'une extension.
pub fn effects() -> Result<Vec<EffectDef>, Box<dyn StdError>> {
    Ok(toml::from_str::<Manifest>(MANIFEST)?.effects)
}

/// L'effet `effect` du paquet, `values` réglées, le reste à son défaut.
fn applied(effect: &str, values: &[(&str, i32)]) -> Result<ExtensionEffect, Box<dyn StdError>> {
    let mut set = BTreeMap::new();
    for (name, value) in values {
        set.insert(EffectToken::new(name)?, EffectValue::Number(*value));
    }
    Ok(ExtensionEffect {
        extension: EffectToken::new("etalonnage")?,
        effect: EffectToken::new(effect)?,
        enabled: true,
        values: set,
    })
}

/// Écrit deux secondes de la mire dans `dir`.
fn media(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let boxes = PATCHES.iter().enumerate().skip(1).map(|(index, color)| {
        let x = index * 80;
        format!(",drawbox=x={x}:y=0:w=80:h={HEIGHT}:c={color}:t=fill")
    });
    let source = format!("color=black:size={WIDTH}x{HEIGHT}:rate=25") + &boxes.collect::<String>();
    let file = dir.join("plages.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", &source]);
    command.args(["-t", "2", "-c:v", "ffv1", "-pix_fmt", "yuv444p"]);
    command.arg(&file);
    run(command, "plages")?;
    Ok(file)
}

/// Le rendu sans perte, en 4:4:4, de la mire sous `effects`.
fn rendered(
    binaries: &FfmpegBinaries,
    dir: &Path,
    applied: Vec<ExtensionEffect>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &media(binaries, dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (WIDTH, HEIGHT))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.extension_effects = applied;
    timeline.add_clip(video, clip)?;
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("etalonnage")?, effects()?);
    let fonts = FontIndex::default();
    let assets = Assets {
        media: &index,
        fonts: &fonts,
        effects: &book,
    };
    let graph = compile(&timeline, assets, None, None)?;
    graph.validate()?;
    let encoded = Encoded {
        dir,
        name: "etalonne",
        args: &["-c:v", "ffv1", "-pix_fmt", "yuv444p", "-c:a", "pcm_s16le"],
        extension: "mkv",
    };
    common::launch(binaries, &graph, encoded)
}

/// La ligne du milieu de la trame `FRAME`, en RGB.
fn row(binaries: &FfmpegBinaries, file: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-i"]);
    command.arg(file);
    let chain = format!(
        "select=eq(n\\,{FRAME}),format=rgb24,crop={WIDTH}:1:0:{}",
        HEIGHT / 2
    );
    command.args(["-vf", &chain, "-frames:v", "1", "-fps_mode", "passthrough"]);
    command.args(["-f", "rawvideo", "-"]);
    let read = command.stdin(Stdio::null()).output()?;
    if !read.status.success() || read.stdout.len() != WIDTH as usize * 3 {
        return Err(format!("ligne : {}", String::from_utf8_lossy(&read.stderr)).into());
    }
    Ok(read.stdout)
}

/// La couleur de chaque plage sous l'effet `effect` réglé par `values` ;
/// `None` sans effet ; `Ok(None)` sans ffmpeg.
pub fn graded(
    name: &str,
    effect: Option<(&str, &[(&str, i32)])>,
) -> Result<Option<Patches>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(name)? else {
        return Ok(None);
    };
    let dir = temp_dir(&format!("etalonnage-{name}"))?;
    let effects = match effect {
        Some((id, values)) => vec![applied(id, values)?],
        None => Vec::new(),
    };
    let line = row(&binaries, &rendered(&binaries, &dir, effects)?)?;
    let mut patches = [[0; 3]; 6];
    for (index, patch) in patches.iter_mut().enumerate() {
        let at = (index * 80 + 40) * 3;
        patch.copy_from_slice(&line[at..at + 3]);
    }
    eprintln!("{name} : {patches:?}");
    // Un dossier de test qui reste n'est qu'un reste : rien à rapporter.
    let _ = fs::remove_dir_all(&dir);
    Ok(Some(patches))
}
