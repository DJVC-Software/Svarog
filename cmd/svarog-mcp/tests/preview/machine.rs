//! Ce que le poste apporte à l'épreuve : le ffmpeg que le serveur
//! trouvera, les médias de `just fixtures` et ceux qu'il écrit ici, et le
//! chemin de l'image refait hors du serveur — la trame que le port rend,
//! encodée par le même encodeur, et ce que ffprobe lit des octets reçus.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{
    BinariesError, FfmpegBinaries, FfmpegFrameSource, FfprobeProber, Frame, FrameSize, FrameSource,
    ProxyPolicy, ThumbnailFormat,
};
use svarog_platform::config::{Config, Sources};
use svarog_project::{Anywhere, Project};
use svarog_render::{
    FfmpegFrameEncoder, FfmpegRenderer, FrameEncoder, FramePreview, FrameRequest, FrameScale,
    Picture,
};
use svarog_timeline::Timecode;
use tokio::runtime::Runtime;

use crate::agent::Outcome;

/// Le plafond d'une image de `preview`, recopié de l'ADR 0007 : c'est sous
/// lui que l'image reçue doit tenir, et sous lui que l'épreuve refait la
/// sienne.
pub const CEILING: usize = 256 * 1024;

/// Délai d'une trame, d'une sonde ou d'une image : aucune n'en approche.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Le poste, tel que l'épreuve le joue : ses binaires, et les ports bâtis
/// dessus comme le serveur bâtit les siens.
pub struct Machine {
    binaries: FfmpegBinaries,
    /// L'exécuteur sur lequel le moteur de rendu lance ses tâches.
    _runtime: Runtime,
    renderer: FfmpegRenderer,
    frames: FfmpegFrameSource<FfprobeProber>,
    encoder: FfmpegFrameEncoder,
}

/// Le poste sait-il jouer l'épreuve `test` ?
///
/// `None` : pas de ffmpeg utilisable, et `SVAROG_REQUIRE_FFMPEG` n'est
/// pas posée — c'est dit sur stderr. Sous elle, le saut est une erreur
/// (`crates/render/tests/common/mod.rs`).
pub fn machine(test: &str) -> Outcome<Option<Machine>> {
    let config = Config::load(&Sources {
        env: environment(),
        file: None,
    })?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let skipped = match runtime.block_on(FfmpegBinaries::discover(&config)) {
        Ok(binaries) => return Ok(Some(Machine::on(binaries, runtime))),
        Err(BinariesError::NotFound { .. }) => "ffmpeg absent".to_owned(),
        Err(BinariesError::TooOld { found, required }) => format!("ffmpeg {found} sous {required}"),
        Err(BinariesError::MissingFilter { name }) => format!("filtre {name} absent de ce ffmpeg"),
        Err(other) => return Err(other.into()),
    };
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!("{test} : {skipped}, et SVAROG_REQUIRE_FFMPEG est posée").into());
    }
    eprintln!("{test} : {skipped}, non joué");
    Ok(None)
}

impl Machine {
    /// Les ports du poste, bâtis comme `cmd/svarog-mcp/src/render.rs` bâtit
    /// les siens : la même hauteur de proxy, le même format d'image.
    fn on(binaries: FfmpegBinaries, runtime: Runtime) -> Self {
        let height = ProxyPolicy::default().max_height;
        let renderer = runtime.block_on(FfmpegRenderer::new(
            binaries.clone(),
            runtime.handle().clone(),
            height,
        ));
        let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), TIMEOUT);
        let ffmpeg = binaries.ffmpeg().to_path_buf();
        let frames = FfmpegFrameSource::new(ffmpeg.clone(), prober, TIMEOUT);
        let encoder =
            FfmpegFrameEncoder::new(ffmpeg, ThumbnailFormat::preferred(&binaries), TIMEOUT);
        Self {
            binaries,
            _runtime: runtime,
            renderer,
            frames,
            encoder,
        }
    }

    /// Les binaires du poste, pour ce qu'une épreuve lit d'un fichier.
    pub const fn binaries(&self) -> &FfmpegBinaries {
        &self.binaries
    }

    /// La trame que le port rend de la timeline de `project`, à `at` et
    /// `width` pixels de large.
    pub fn rendered(&self, project: &Project, at: Timecode, width: u32) -> Outcome<Arc<Frame>> {
        let request = FrameRequest {
            timeline: &project.timeline,
            media: &project.media,
            at,
            size: FrameScale::Width(width.try_into()?),
            subtitles: None,
        };
        Ok(self.renderer.render_frame(request)?.frame)
    }

    /// L'image que le port rend de la timeline du projet sauvegardé en
    /// `project`, à `at` et `width` pixels de large, encodée sous le
    /// plafond.
    pub fn timeline_image(&self, project: &Path, at: Timecode, width: u32) -> Outcome<Picture> {
        let project = loaded(project)?;
        let frame = self.rendered(&project, at, width)?;
        self.encoded(&frame, CEILING)
    }

    /// La trame que [`FrameSource`] rend de `media` à `at` dans la classe
    /// `size`.
    pub fn media_frame(&self, media: &Path, at: Timecode, size: FrameSize) -> Outcome<Arc<Frame>> {
        Ok(self.frames.frame_at(media, at, size)?)
    }

    /// L'image que [`FrameSource`] rend de `media` à `at` dans la classe
    /// `size`, encodée sous le plafond.
    pub fn media_image(&self, media: &Path, at: Timecode, size: FrameSize) -> Outcome<Picture> {
        let frame = self.media_frame(media, at, size)?;
        self.encoded(&frame, CEILING)
    }

    /// `frame` encodée comme le serveur l'encode, par le même encodeur,
    /// sous `ceiling` octets : [`CEILING`] pour refaire l'image du
    /// serveur, `usize::MAX` pour celle de la meilleure qualité.
    pub fn encoded(&self, frame: &Frame, ceiling: usize) -> Outcome<Picture> {
        Ok(self.encoder.encode(frame, ceiling)?)
    }

    /// Un média de deux images de bruit, 1920 × 1080 à une image par
    /// seconde, écrit dans `dir` : un gris moyen sous un bruit uniforme
    /// d'amplitude `amplitude`, par le filtre `noise` à sa graine par
    /// défaut. Sans perte (`ffv1`) : la trame décodée est celle que le
    /// filtre a tirée, et non ce qu'un encodeur avec perte en aurait
    /// gardé ; 1080 lignes, pour qu'aucun proxy ne soit encodé à l'import.
    pub fn noisy(&self, dir: &Path, amplitude: u32) -> Outcome<PathBuf> {
        let media = dir.join(format!("bruit-{amplitude}.mkv"));
        let source = format!("color=c=gray:s=1920x1080:r=1,noise=alls={amplitude}:allf=u");
        let output = Command::new(self.binaries.ffmpeg())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(&source)
            .args(["-t", "2", "-c:v", "ffv1"])
            .arg(&media)
            .stdin(Stdio::null())
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("bruit {amplitude} : ffmpeg {} :\n{stderr}", output.status).into());
        }
        Ok(media)
    }

    /// Le format qu'une image doit avoir sur ce poste, et le type que son
    /// bloc annonce : WebP si son ffmpeg liste `libwebp`, PNG sinon. Lu du
    /// catalogue des encodeurs, pas de ce que le serveur décide.
    pub fn picture_format(&self) -> (&'static str, &'static str) {
        if self.binaries.has_encoder("libwebp") {
            ("webp", "image/webp")
        } else {
            ("png", "image/png")
        }
    }

    /// Le codec et les dimensions que ffprobe lit des octets `image` :
    /// `webp,480,270`. L'image passe par un fichier de `dir`.
    pub fn probed(&self, image: &[u8], dir: &Path) -> Outcome<String> {
        let file = dir.join("recue.img");
        fs::write(&file, image)?;
        let output = Command::new(self.binaries.ffprobe())
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name,width,height",
            ])
            .args(["-of", "csv=p=0"])
            .arg(&file)
            .stdin(Stdio::null())
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("ffprobe {} :\n{stderr}", output.status).into());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }
}

impl Machine {
    /// Le niveau moyen du son de `file`, en dB, que `volumedetect` mesure.
    pub fn loudness(&self, file: &Path) -> Outcome<f64> {
        let output = Command::new(self.binaries.ffmpeg())
            .args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"])
            .arg(file)
            .args(["-map", "0:a", "-af", "volumedetect", "-f", "null", "-"])
            .stdin(Stdio::null())
            .output()?;
        let report = String::from_utf8_lossy(&output.stderr).into_owned();
        let level = report
            .split("mean_volume:")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .ok_or_else(|| format!("volumedetect sans mesure :\n{report}"))?;
        Ok(level.parse()?)
    }

    /// Les genres des flux de `file`, dans l'ordre, que ffprobe lit :
    /// `video,audio`.
    pub fn stream_kinds(&self, file: &Path) -> Outcome<String> {
        let output = Command::new(self.binaries.ffprobe())
            .args(["-v", "error", "-show_entries", "stream=codec_type"])
            .args(["-of", "csv=p=0"])
            .arg(file)
            .stdin(Stdio::null())
            .output()?;
        let kinds: Vec<String> = String::from_utf8(output.stdout)?
            .lines()
            .map(str::to_owned)
            .collect();
        Ok(kinds.join(","))
    }
}

/// Le média `name` de `just fixtures`, recopié dans `dir` : sous la
/// racine que le serveur déclare.
///
/// # Errors
///
/// Une fixture absente : le poste a ffmpeg, puisque l'épreuve joue, mais
/// `just fixtures` n'a pas tourné.
pub fn fixture(name: &str, dir: &Path) -> Outcome<PathBuf> {
    let source = std::env::var_os("FIXTURES_DIR")
        .map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
            PathBuf::from,
        )
        .join(name);
    if !source.is_file() {
        return Err(format!("{} absent : lancer `just fixtures`", source.display()).into());
    }
    let copy = dir.join(name);
    fs::copy(&source, &copy)?;
    Ok(copy)
}

/// Le projet que le serveur a sauvegardé en `project`, relu de son
/// fichier : la timeline et l'index que le serveur tenait.
pub fn loaded(project: &Path) -> Outcome<Project> {
    Ok(svarog_project::load(project, &[], &Anywhere)?.project)
}

/// L'environnement du processus, lu comme `main.rs` le lit : avec perte
/// plutôt qu'en paniquant sur une valeur qui n'est pas de l'Unicode.
fn environment() -> std::collections::BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}
