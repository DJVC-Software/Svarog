//! Le banc des épreuves d'aperçu : le moteur du poste, les sources dont
//! chaque trame est identifiable, la timeline qui les monte, et le rendu
//! **entier** contre lequel une trame se compare.
//!
//! Il vit à part de `frame.rs` pour que les cinq fichiers du dossier s'y
//! servent sans le recopier, et parce que les critères et leur outillage
//! ne sont pas la même responsabilité.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.

pub(crate) use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, Frame, MediaIndex, ProxyPolicy};
use svarog_render::{
    Error, FfmpegRenderer, FilterGraph, FontIndex, FramePreview, FrameRequest, FrameScale, Input,
    Previewed, compile,
};
use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};
use tokio::runtime::Runtime;

use super::common::{self, run};

pub(crate) type TestResult = Result<(), Box<dyn StdError>>;

/// La timeline des épreuves de grille, et les sources : mêmes dimensions
/// des deux côtés, pour que seul le calage les sépare.
pub(crate) const RESOLUTION: (u32, u32) = (640, 360);

/// Les instants où la table de l'en-tête sépare les deux lectures, en
/// trames de la timeline.
pub(crate) const SEPARATING: [i64; 6] = [1, 2, 6, 7, 11, 12];

/// La coupe du montage de [`cut_and_gap`], en trames : 0,96 s.
const CUT: i64 = 24;

/// Le début de son trou, en trames : 1,96 s.
const GAP: i64 = 49;

/// La reprise après le trou, en trames : 2,04 s.
const RESUME: i64 = 51;

/// Les instants comparés sur ce montage : les trames 0, 1 et 3 du
/// deuxième segment, puis du quatrième.
///
/// Les deux premières ne sont pas interchangeables. À l'index 0 une
/// fenêtre d'aperçu tronquée à `at + 1/R` ne capte aucune trame de
/// source et descend d'une trame ; à l'index 1 elle en capte une et ne
/// bouge pas. Le même segment se rendait donc juste à l'une et faux à
/// l'autre.
pub(crate) const ACROSS: [i64; 6] = [CUT, CUT + 1, CUT + 3, RESUME, RESUME + 1, RESUME + 3];

/// Le moteur, son ffmpeg, l'exécuteur sur lequel il vit et le dossier du
/// test.
pub(crate) struct Lab {
    pub(crate) binaries: FfmpegBinaries,
    pub(crate) dir: PathBuf,
    renderer: FfmpegRenderer,
    // Déclaré après le moteur : le `Handle` qu'il tient vit sur lui.
    _runtime: Runtime,
}

impl Lab {
    /// Le moteur du test `name`, ou `None` si ce poste n'a pas de ffmpeg
    /// utilisable — une **erreur** sous `SVAROG_REQUIRE_FFMPEG`.
    pub(crate) fn open(name: &str) -> Result<Option<Self>, Box<dyn StdError>> {
        let Some(binaries) = common::ffmpeg(name)? else {
            return Ok(None);
        };
        let runtime = common::runtime()?;
        let renderer = runtime.block_on(FfmpegRenderer::new(
            binaries.clone(),
            runtime.handle().clone(),
            ProxyPolicy::default().max_height,
        ));
        Ok(Some(Self {
            binaries,
            dir: common::temp_dir(name)?,
            renderer,
            _runtime: runtime,
        }))
    }

    /// La trame que `request` demande, par le port lui-même.
    ///
    /// L'image seule : ce que la plupart des épreuves du dossier
    /// comparent. D'où elle a été lue se demande par [`Lab::previewed`].
    pub(crate) fn frame(&self, request: FrameRequest<'_>) -> Result<Arc<Frame>, Error> {
        Ok(self.previewed(request)?.frame)
    }

    /// La trame **et son origine**, telles que le port les rend (SV-287).
    pub(crate) fn previewed(&self, request: FrameRequest<'_>) -> Result<Previewed, Error> {
        self.renderer.render_frame(request)
    }
}

/// La demande d'aperçu de `on.0` à `at`, à l'échelle `size`, les médias
/// de `on.1`.
///
/// Les deux emprunts tiennent ensemble parce que le port les porte
/// ensemble : la timeline nomme des médias, et l'index dit où ils sont.
pub(crate) fn request<'a>(
    on: (&'a Timeline, &'a MediaIndex),
    at: Timecode,
    size: FrameScale,
) -> FrameRequest<'a> {
    FrameRequest {
        timeline: on.0,
        media: on.1,
        at,
        size,
        subtitles: None,
    }
}

/// Le graphe de `timeline` sur `window`, tel que l'adaptateur le compile.
pub(crate) fn graph(
    timeline: &Timeline,
    media: &MediaIndex,
    window: Option<TimeRange>,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let fonts = FontIndex::default();
    let compiled = compile(timeline, common::assets(media, &fonts), window, None)?;
    compiled.validate()?;
    Ok(compiled)
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Écrit en `path` quatre secondes à `rate` dont la trame `N` est un
/// aplat de luminance `40 + N`, **sans perte** : un encodage avec pertes
/// pourrait rendre identiques deux trames voisines, et une concordance
/// serait alors une illusion.
fn graded(binaries: &FfmpegBinaries, path: &Path, rate: &str, size: (u32, u32)) -> TestResult {
    let (width, height) = size;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg(format!(
        "color=c=black:s={width}x{height}:r={rate}:d=4,geq=lum='40+N':cb=128:cr=128"
    ));
    command.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    command.args([
        "-t",
        "4",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-qp",
        "0",
    ]);
    command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
    command.arg(path);
    run(command, "source graduée")
}

/// Le média gradué de `rate` et `size`, sondé dans un index.
pub(crate) fn imported(
    binaries: &FfmpegBinaries,
    dir: &Path,
    rate: &str,
    size: (u32, u32),
) -> Result<(MediaIndex, MediaId), Box<dyn StdError>> {
    let (width, height) = size;
    let name = format!("graded-{}-{width}x{height}.mp4", rate.replace('/', "-"));
    let file = dir.join(name);
    if !file.exists() {
        graded(binaries, &file, rate, size)?;
    }
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let mut ids = IdGen::new();
    let media = index.import(&prober, &mut ids, &file)?;
    Ok((index, media))
}

/// Une timeline de `resolution` à 25 i/s, d'un seul clip de deux secondes
/// posé à zéro et lisant sa source depuis zéro.
pub(crate) fn one_clip(
    index: &MediaIndex,
    media: MediaId,
    resolution: (u32, u32),
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        resolution,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    timeline.add_clip(track, clip)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Un montage de quatre segments : deux clips bout à bout, un trou de
/// deux trames, un dernier clip — trois secondes, 75 trames.
///
/// **Aucune de ses deux coupes ne tombe sur la grille d'une source.**
/// 0,96 s et 2,04 s ne sont un multiple entier d'aucune des périodes de
/// 12, 24, 30 ou 30000/1001 i/s, et chaque clip lit sa source à
/// l'instant où il est posé. C'est la seule géométrie du dossier qui
/// mette `compile/capture.rs` à l'épreuve : un début de lecture hors
/// grille de source, dans un segment qui ne commence pas à zéro.
pub(crate) fn cut_and_gap(
    index: &MediaIndex,
    media: MediaId,
    resolution: (u32, u32),
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        resolution,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let reference = index.media_ref(media).ok_or("média absent de l'index")?;
    for (from, to) in [(0, CUT), (CUT, GAP), (RESUME, 75)] {
        let (start, end) = (at(from)?, at(to)?);
        let source = TimeRange::new(start, end.checked_sub(start)?)?;
        let clip = Clip::new(timeline.fresh()?, &reference, source, start)?;
        timeline.add_clip(track, clip)?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Les trames RGBA que `graph` rend, dans l'ordre, lues du flux brut.
///
/// Sans encodeur entre le graphe et l'assertion : ce qui se compare est
/// ce que le graphe écrit. La seconde sortie est jetée, et elle est
/// obligatoire — sans elle ffmpeg refuse de lier le graphe.
pub(crate) fn rendered(
    lab: &Lab,
    graph: &FilterGraph,
    name: &str,
) -> Result<Vec<Vec<u8>>, Box<dyn StdError>> {
    let script = lab.dir.join(format!("{name}.txt"));
    fs::write(&script, graph.to_string())?;
    let raw = lab.dir.join(format!("{name}.rgba"));
    let mut command = Command::new(lab.binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for input in &graph.inputs {
        match input {
            Input::File(path) => command.arg("-i").arg(path),
            Input::Still(path) => command.args(["-loop", "1", "-i"]).arg(path),
            Input::Sequence { pattern, sequence } => {
                let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
                command.args(["-framerate", &rate, "-start_number"]);
                command
                    .arg(sequence.first.to_string())
                    .arg("-i")
                    .arg(pattern)
            }
            Input::Lavfi(description) => command.args(["-f", "lavfi", "-i", description]),
        };
    }
    command.arg("-/filter_complex").arg(&script);
    command.args(["-map", &graph.outputs.0.to_string()]);
    command.args(["-f", "rawvideo", "-pix_fmt", "rgba"]);
    command.arg(&raw);
    command.args(["-map", &graph.outputs.1.to_string()]);
    command.args(["-f", "null", "-"]);
    run(command, "rendu brut")?;
    let bytes = fs::read(&raw)?;
    let stride = usize::try_from(RESOLUTION.0 * RESOLUTION.1)? * 4;
    Ok(bytes.chunks_exact(stride).map(<[u8]>::to_vec).collect())
}

/// L'instant de la trame `k` d'une timeline à 25 i/s.
pub(crate) fn at(k: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::from_frames(k, FrameRate::FPS_25)?)
}
