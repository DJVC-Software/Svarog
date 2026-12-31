//! Le cas d'usage d'import sur les fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5), avec les vrais adaptateurs ffmpeg. Le banc
//! est ici ; les tests sont à côté : `import.rs` — trois médias importés
//! et listés, le proxy et la vignette là où la politique les demande, le
//! réimport d'un même contenu, un import qui échoue — et `change.rs` — la
//! suppression d'un média non référencé et le refus d'un référencé, le
//! relien, l'image lue sur le proxy, refait quand le cache l'a évincé.
//! Ce que le service décide sans ffmpeg — la politique, les messages —
//! est testé dans le crate. Les fichiers vont dans un dossier temporaire
//! par test.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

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
    FfprobeProber, ImportPolicy, ImportReport, MediaIndex, MediaService, Prober, ProxyPolicy,
    ProxyRule, ServiceDeps, ThumbnailFormat,
};
use svarog_timeline::{IdGen, MediaId};

mod beats;
mod change;
mod import;
mod sequence;
mod waveform;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un gibioctet : rien n'est évincé pendant un test.
const CAP: u64 = 1 << 30;

/// Ce qui varie d'un banc à l'autre : le plafond du cache, et si la
/// politique demande une vignette par média.
#[derive(Clone, Copy)]
struct Setup {
    max_bytes: u64,
    thumbnails: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            max_bytes: CAP,
            thumbnails: true,
        }
    }
}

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

// Second oracle : `ffmpeg -encoders` liste-t-il `libwebp` ?
fn webp_encoder_installed() -> Result<bool, io::Error> {
    let output = process::Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some("libwebp")))
}

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-service-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Ce qu'un test a sous la main : le service sur un cache à lui, le
/// générateur du projet, et le dossier qui porte tout.
struct Bench {
    service: MediaService,
    ids: IdGen,
    root: PathBuf,
}

/// Le banc de `test`, sous une politique qui demande un proxy au-delà de
/// 720 lignes — la 4K en a un, la 720p non — et une vignette par média,
/// avec un cache que rien n'évince.
/// `None` : pas de ffmpeg sur ce poste, rien à produire.
fn bench(test: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    bench_with(test, Setup::default())
}

/// Le banc de `test` sous `setup`.
fn bench_with(test: &str, setup: Setup) -> Result<Option<Bench>, Box<dyn StdError>> {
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
    let root = temp_dir(test)?;
    let deps = deps(&root, setup)?;
    Ok(Some(Bench {
        service: MediaService::new(deps),
        ids: IdGen::new(),
        root,
    }))
}

/// Les vrais adaptateurs ffmpeg — une seule sonde, partagée entre le
/// service et la source de trames —, un cache sous `root`, un index vide.
fn deps(root: &Path, setup: Setup) -> Result<ServiceDeps, Box<dyn StdError>> {
    let prober: Arc<dyn Prober> = Arc::new(FfprobeProber::new(
        PathBuf::from("ffprobe"),
        Duration::from_secs(30),
    ));
    let format = if webp_encoder_installed()? {
        ThumbnailFormat::WebP
    } else {
        ThumbnailFormat::Png
    };
    let ffmpeg = || PathBuf::from("ffmpeg");
    let minute = Duration::from_secs(60);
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
        thumbnails: Arc::new(FfmpegThumbnailer::new(ffmpeg(), format, minute)),
        waveforms: Arc::new(FfmpegWaveformExtractor::new(ffmpeg(), minute)),
        loudness: Arc::new(FfmpegLoudnessMeter::new(ffmpeg(), minute)),
        beats: Arc::new(FfmpegBeatTracker::new(ffmpeg(), minute)),
        silences: Arc::new(FfmpegSilenceDetector::new(ffmpeg(), minute)),
        audio: Arc::new(FfmpegAudioExtractor::new(ffmpeg(), minute)),
        cache: DiskCache::new(root.join("cache"), setup.max_bytes)?,
        index: MediaIndex::default(),
        policy: ImportPolicy {
            proxy: ProxyRule::WhenLargerThan { height: 720 },
            thumbnails: setup.thumbnails,
        },
    })
}

impl Bench {
    fn import(&mut self, fixture: &str) -> Result<ImportReport, Box<dyn StdError>> {
        Ok(self
            .service
            .import(&mut self.ids, &fixtures_dir().join(fixture))?)
    }

    /// Les trois médias du critère d'acceptation, dans cet ordre : la 4K
    /// avec son, le sinus sans image, la 720p sans son.
    fn import_three(&mut self) -> Result<[ImportReport; 3], Box<dyn StdError>> {
        Ok([
            self.import("testsrc-4k-5s.mp4")?,
            self.import("sine-440-10s.wav")?,
            self.import("testsrc-720p-noaudio-5s.mp4")?,
        ])
    }

    /// Copie `fixture` sous `name` dans le dossier du test.
    fn copy(&self, fixture: &str, name: &str) -> io::Result<PathBuf> {
        let copy = self.root.join(name);
        fs::copy(fixtures_dir().join(fixture), &copy)?;
        Ok(copy)
    }

    fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Les vignettes sous l'empreinte de `id` dans le cache — `thumb.<ext>`,
    /// une au plus, à côté d'un éventuel proxy.
    fn thumbnails_of(&self, id: MediaId) -> Result<usize, Box<dyn StdError>> {
        let print = self.service.info(id)?.fingerprint.to_string();
        Ok(fs::read_dir(self.cache_dir().join(print))?
            .filter_map(Result::ok)
            .filter(|file| file.file_name().to_string_lossy().starts_with("thumb."))
            .count())
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

/// Codec, largeur et hauteur du premier flux vidéo de `path`, par le vrai
/// ffprobe : `h264,960,540`.
fn probe(path: &Path) -> Result<String, Box<dyn StdError>> {
    let output = process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=codec_name,width,height")
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
