//! Le banc : le service sur les vrais adaptateurs ffmpeg, un cache et un
//! dossier temporaire par test, les fixtures de `just fixtures`, et les
//! oracles du poste — `ffmpeg` sur le `PATH`, un `sh` pour rejouer.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{
    DiskCache, FfmpegAudioExtractor, FfmpegBeatTracker, FfmpegFrameSource, FfmpegLoudnessMeter,
    FfmpegProxyMaker, FfmpegSilenceDetector, FfmpegThumbnailer, FfmpegWaveformExtractor,
    FfprobeProber, ImportPolicy, MediaIndex, MediaService, Prober, ProxyPolicy, ProxyRule,
    ServiceDeps, ThumbnailFormat,
};
use svarog_timeline::IdGen;

// Oracle indépendant de l'adaptateur : le système résout `ffmpeg` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

// Un `sh` sur le `PATH` : celui du système, ou celui de Git sous Windows.
pub(crate) fn shell_installed() -> bool {
    process::Command::new("sh")
        .args(["-c", "true"])
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Le service sur les vrais adaptateurs, un cache sous `root`, un proxy
/// pour toute source qui a une image, une vignette par média.
pub(crate) struct Bench {
    pub(crate) service: MediaService,
    pub(crate) ids: IdGen,
    root: PathBuf,
}

/// `None` : pas de ffmpeg sur ce poste, rien à lancer.
pub(crate) fn bench(test: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    if !fixtures_dir().join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            fixtures_dir().display()
        )
        .into());
    }
    let root = std::env::temp_dir().join(format!(
        "svarog-media-journal-{}-{test}",
        std::process::id()
    ));
    fs::create_dir_all(&root)?;
    Ok(Some(Bench {
        service: MediaService::new(deps(&root)?),
        ids: IdGen::new(),
        root,
    }))
}

// Une seule sonde, partagée entre le service et la source de trames ;
// PNG pour la vignette, que tout ffmpeg sait encoder.
fn deps(root: &Path) -> Result<ServiceDeps, Box<dyn StdError>> {
    let prober: Arc<dyn Prober> = Arc::new(FfprobeProber::new(
        PathBuf::from("ffprobe"),
        Duration::from_secs(30),
    ));
    let ffmpeg = || PathBuf::from("ffmpeg");
    Ok(ServiceDeps {
        prober: Arc::clone(&prober),
        frames: Arc::new(FfmpegFrameSource::new(
            ffmpeg(),
            prober,
            Duration::from_secs(30),
        )),
        proxies: Arc::new(FfmpegProxyMaker::new(
            ffmpeg(),
            ProxyPolicy::default(),
            Duration::from_secs(120),
        )),
        thumbnails: Arc::new(FfmpegThumbnailer::new(
            ffmpeg(),
            ThumbnailFormat::Png,
            Duration::from_secs(60),
        )),
        waveforms: Arc::new(FfmpegWaveformExtractor::new(
            ffmpeg(),
            Duration::from_secs(60),
        )),
        loudness: Arc::new(FfmpegLoudnessMeter::new(ffmpeg(), Duration::from_secs(60))),
        beats: Arc::new(FfmpegBeatTracker::new(ffmpeg(), Duration::from_secs(60))),
        silences: Arc::new(FfmpegSilenceDetector::new(
            ffmpeg(),
            Duration::from_secs(60),
        )),
        audio: Arc::new(FfmpegAudioExtractor::new(ffmpeg(), Duration::from_secs(60))),
        cache: DiskCache::new(root.join("cache"), 1 << 30)?,
        index: MediaIndex::default(),
        policy: ImportPolicy {
            proxy: ProxyRule::Always,
            thumbnails: true,
        },
    })
}

impl Bench {
    /// Copie `fixture` sous `name` dans le dossier du test.
    pub(crate) fn copy(&self, fixture: &str, name: &str) -> io::Result<PathBuf> {
        let copy = self.root.join(name);
        fs::copy(fixtures_dir().join(fixture), &copy)?;
        Ok(copy)
    }

    pub(crate) fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

/// Le chemin tel que la ligne doit le citer : entre apostrophes, tel quel
/// — le dossier temporaire du système n'en porte pas.
pub(crate) fn quoted(path: &Path) -> Result<String, Box<dyn StdError>> {
    let text = path.to_str().ok_or("chemin non UTF-8")?;
    if text.contains('\'') {
        return Err(format!("le dossier temporaire porte une apostrophe : {text}").into());
    }
    Ok(format!("'{text}'"))
}
