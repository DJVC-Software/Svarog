//! Une toile noire pour mesurer ce qu'un titre ou un sous-titre dessine
//! (SV-423, SV-424) : une seconde de noir 320 × 240, un calque ou un
//! script ASS par-dessus, un rendu sans perte, et la trame d'un instant
//! lue en `rgb24` brut, trois octets par pixel.
//!
//! Sur du noir, tout pixel coloré vient de ce qui est posé dessus.

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{FontIndex, compile};
use svarog_timeline::{
    Clip, FrameRate, IdGen, TextLayer, TextMotion, TextStyle, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind,
};

use super::{assets, render_lossless, run, temp_dir};

/// La taille de la toile.
pub const RESOLUTION: (u32, u32) = (320, 240);

/// Une trame `rgb24`, ligne par ligne.
pub struct Frame(pub Vec<u8>);

impl Frame {
    /// Les pixels que `keep` retient, en `(x, y)`.
    pub fn points(&self, keep: impl Fn([u8; 3]) -> bool) -> Vec<(usize, usize)> {
        let width = RESOLUTION.0 as usize;
        self.0
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, rgb)| keep(**rgb))
            .map(|(at, _)| (at % width, at / width))
            .collect()
    }
}

/// Ce qu'un rendu de la toile pose dessus.
pub enum Over<'a> {
    /// Un calque texte, visible toute la seconde.
    Layer(&'a str, TextStyle),
    /// Un script ASS incrusté.
    Script(&'a Path),
    /// Un calque texte animé, visible toute la seconde (SV-427).
    Moving(&'a str, TextStyle, TextMotion),
}

/// Les trames aux instants `at` (secondes, `"0.5"`) d'un rendu de la
/// toile sous `over`, nommé `name`.
pub fn drawn(
    binaries: &FfmpegBinaries,
    fonts: &FontIndex,
    over: Over<'_>,
    (name, at): (&str, &[&str]),
) -> Result<Vec<Frame>, Box<dyn StdError>> {
    let dir = temp_dir(&format!("toile-{name}"))?;
    let media = dir.join("noir.mp4");
    black(binaries, &media)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &media)?;
    let (layer, script) = match over {
        Over::Layer(text, style) => (Some((text, style, TextMotion::default())), None),
        Over::Script(path) => (None, Some(path)),
        Over::Moving(text, style, motion) => (Some((text, style, motion)), None),
    };
    let timeline = timeline(&index, id, layer)?;
    let graph = compile(&timeline, assets(&index, fonts), None, script)?;
    let rendered = render_lossless(binaries, &graph, &dir, name)?;
    let frames = at
        .iter()
        .map(|instant| rgb(binaries, &rendered, &dir, instant))
        .collect::<Result<Vec<_>, _>>()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(frames)
}

/// Écrit en `path` une seconde de noir, avec du silence.
fn black(binaries: &FfmpegBinaries, path: &Path) -> Result<(), Box<dyn StdError>> {
    let (width, height) = RESOLUTION;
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
    command.arg(format!("color=c=black:size={width}x{height}:rate=25"));
    command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", "1"]);
    command.args([
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
    ]);
    command.args(["-c:a", "aac"]);
    command.arg(path);
    run(command, "média noir")
}

/// La seconde de noir, et le calque `layer` tout du long s'il y en a un.
fn timeline(
    index: &MediaIndex,
    id: svarog_timeline::MediaId,
    layer: Option<(&str, TextStyle, TextMotion)>,
) -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(id).ok_or("média absent")?;
    let whole = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, whole, Timecode::new(0, 1)?)?;
    timeline.add_clip(track, clip)?;
    if let Some((text, style, motion)) = layer {
        let titles = timeline.add_track(TrackKind::Text, "Titres")?;
        let mut layer = TextLayer::new(timeline.fresh()?, whole, text, style)?;
        layer.motion = motion;
        timeline.add_layer(titles, layer)?;
    }
    Ok(timeline)
}

/// La trame de l'instant `at`, en `rgb24` brut.
fn rgb(
    binaries: &FfmpegBinaries,
    video: &Path,
    dir: &Path,
    at: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let raw = dir.join(format!("trame-{at}.rgb"));
    let mut command = Command::new(binaries.ffmpeg());
    command.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-ss",
        at,
        "-i",
    ]);
    command.arg(video);
    command.args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24"]);
    command.arg(&raw);
    run(command, "extraction de trame")?;
    Ok(Frame(fs::read(&raw)?))
}
