//! Les adaptateurs ffmpeg sur des chemins qui ne sont pas de l'ASCII sans
//! espaces (docs/INGENIERIE.md § 3.5, SV-066) : une fixture de
//! `just fixtures` copiée sous `dossier avec espaces/vidéo — été ü.mp4`,
//! dans un dossier temporaire par test, puis sondée, importée, décodée,
//! réduite en proxy et lue en forme d'onde — le cache lui aussi sous un
//! nom avec espaces et accents. Le banc est ici ; les tests sont à côté :
//! `spaced.rs` sur les trois systèmes, `windows.rs` pour ce que seul
//! Windows a — le préfixe `\\?\`, les chemins au-delà de `MAX_PATH`, les
//! séparateurs `/`, un nom qui n'est pas de l'Unicode.
//!
//! Les chemins se construisent par [`Path::join`], jamais par
//! concaténation de chaînes : c'est le séparateur du système qui est
//! sous test, pas celui du test. Les copies vont dans le dossier
//! temporaire du système et non sous `target/fixtures` : nextest lance
//! les tests en parallèle, et une copie en cours d'écriture serait lue
//! par un voisin.
//!
//! Règle du crate quand `ffmpeg` manque — `#[ignore]` est statique, il
//! ne peut pas regarder le poste : le banc le dit sur stderr et le test
//! rend `Ok(())`, sans effet ; avec `ffmpeg` mais sans fixtures, il
//! échoue en disant quoi lancer, parce que la CI génère toujours les
//! fixtures avant de tester.

// Un test sans effet se dit au lecteur du journal ; le test n'installe
// aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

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
    FfprobeProber, Frame, ImportPolicy, ImportReport, MediaIndex, MediaService, Prober,
    ProxyPolicy, ProxyRule, ServiceDeps, ThumbnailFormat,
};
use svarog_timeline::{IdGen, Timecode};

mod spaced;
#[cfg(windows)]
mod windows;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un gibioctet : rien n'est évincé pendant un test.
const CAP: u64 = 1 << 30;

/// La fixture copiée : 1080p, dix secondes, image et son, donc un proxy
/// sous la politique du banc et une forme d'onde à lire.
const FIXTURE: &str = "testsrc-1080p-10s.mp4";

/// Le dossier et le nom sous lesquels la fixture est copiée : espaces,
/// lettres accentuées, tiret cadratin.
const DIR: &str = "dossier avec espaces";
const FILE: &str = "vidéo — été ü.mp4";

/// La racine du cache, elle aussi hors ASCII.
const CACHE: &str = "cache — été ü";

/// Les fixtures sont à 25 i/s : une trame vaut 40 ms.
const FRAME: (i64, u32) = (1, 25);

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
    let dir = std::env::temp_dir().join(format!("svarog-media-paths-{}-{name}", process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// La fixture à copier : `None`, dit sur stderr, sans ffmpeg sur ce
/// poste ; une erreur qui dit quoi lancer sans les fixtures.
fn fixture() -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        eprintln!("paths : ffmpeg absent de ce poste, test sans effet");
        return Ok(None);
    }
    let dir = fixtures_dir();
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    Ok(Some(dir.join(FIXTURE)))
}

/// Ce qu'un test a sous la main : le service sur un cache à lui, le
/// générateur du projet, le dossier qui porte tout et la copie de la
/// fixture sous son chemin avec espaces.
struct Bench {
    service: MediaService,
    ids: IdGen,
    root: PathBuf,
    source: PathBuf,
}

impl Bench {
    /// Le banc de `test` sous un dossier temporaire à lui.
    /// `None` : pas de ffmpeg sur ce poste, rien à vérifier.
    fn new(test: &str) -> Result<Option<Self>, Box<dyn StdError>> {
        Self::at(temp_dir(test)?)
    }

    /// Le banc sous `root`, créé s'il manque : la copie de la fixture
    /// dans `dossier avec espaces`, le cache sous son nom accentué, une
    /// politique qui demande un proxy au-delà de 720 lignes — la 1080p
    /// en a un — et une vignette par média.
    fn at(root: PathBuf) -> Result<Option<Self>, Box<dyn StdError>> {
        let Some(fixture) = fixture()? else {
            return Ok(None);
        };
        let dir = root.join(DIR);
        fs::create_dir_all(&dir)?;
        let source = dir.join(FILE);
        fs::copy(fixture, &source)?;
        let service = MediaService::new(deps(&root.join(CACHE))?);
        Ok(Some(Self {
            service,
            ids: IdGen::new(),
            root,
            source,
        }))
    }

    /// Importe `path` — la copie du banc, ou une autre écriture de son
    /// chemin.
    fn import(&mut self, path: &Path) -> Result<ImportReport, Box<dyn StdError>> {
        Ok(self.service.import(&mut self.ids, path)?)
    }

    fn cache_dir(&self) -> PathBuf {
        self.root.join(CACHE)
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

/// Les vrais adaptateurs ffmpeg — une seule sonde, partagée entre le
/// service et la source de trames —, un cache en `cache`, un index vide.
/// Vignettes en PNG, l'encodeur natif que tout ffmpeg a : le choix
/// WebP ou PNG n'est pas ce que ce banc regarde.
fn deps(cache: &Path) -> Result<ServiceDeps, Box<dyn StdError>> {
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
        cache: DiskCache::new(cache.to_path_buf(), CAP)?,
        index: MediaIndex::default(),
        policy: ImportPolicy {
            proxy: ProxyRule::WhenLargerThan { height: 720 },
            thumbnails: true,
        },
    })
}

/// Codec, largeur et hauteur du premier flux vidéo de `path`, par le vrai
/// ffprobe : `h264,960,540`.
fn probe_video(path: &Path) -> Result<String, Box<dyn StdError>> {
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

/// `|actual − seconds| ≤ 1 trame`, à 25 i/s.
fn within_a_frame(actual: Timecode, seconds: i64) -> Result<bool, Box<dyn StdError>> {
    let frame = Timecode::new(FRAME.0, FRAME.1)?;
    let gap = actual.checked_sub(Timecode::new(seconds, 1)?)?;
    Ok(gap <= frame && gap >= Timecode::new(-FRAME.0, FRAME.1)?)
}

/// Une image décodée, pas un tampon vide : au moins un pixel dont une
/// composante de couleur n'est pas nulle — l'alpha, lui, vaut toujours
/// 255 en RGBA et ne prouverait rien.
fn has_a_picture(frame: &Frame) -> bool {
    let (pixels, _short_tail) = frame.data.as_chunks::<4>();
    pixels
        .iter()
        .any(|[red, green, blue, _alpha]| *red != 0 || *green != 0 || *blue != 0)
}
