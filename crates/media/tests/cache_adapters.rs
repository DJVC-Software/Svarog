//! Les adaptateurs branchés sur le cache, sur les fixtures de `just
//! fixtures` (docs/INGENIERIE.md § 3.5) : chacun écrit au chemin que
//! [`DiskCache::get_or_create`] lui donne — l'extrait audio, la bande de
//! vignettes, les pics d'une forme d'onde relus depuis le `.peaks` — et
//! la seconde demande rend le fichier sans rien produire. Le proxy et la
//! vignette passent par le service (`tests/service/`).
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::{NonZeroU8, NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    AudioFormat, AudioSource, AudioSpec, CacheCategory, CacheKey, DiskCache, Error,
    FfmpegAudioExtractor, FfmpegThumbnailer, FfmpegWaveformExtractor, FfprobeProber, MediaEntry,
    MediaIndex, ThumbnailFormat, read_peaks, write_peaks,
};
use svarog_timeline::IdGen;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un gibioctet : rien n'est évincé pendant un test.
const CAP: u64 = 1 << 30;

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
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-cache-adapters-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Ce qu'un test a sous la main : l'entrée d'index d'une fixture et un
/// cache à lui.
struct Bench {
    entry: MediaEntry,
    cache: DiskCache,
    root: PathBuf,
}

/// `None` : pas de ffmpeg sur ce poste, rien à produire.
fn bench(test: &str, fixture: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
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
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &dir.join(fixture))?;
    let entry = index
        .entry(id)
        .ok_or("média importé absent de l'index")?
        .clone();
    let root = temp_dir(test)?;
    Ok(Some(Bench {
        entry,
        cache: DiskCache::new(root.join("cache"), CAP)?,
        root,
    }))
}

impl Bench {
    fn key(&self, category: CacheCategory) -> CacheKey {
        CacheKey {
            fingerprint: self.entry.fingerprint,
            category,
        }
    }

    /// La seconde demande de `key` : le producteur ne doit pas être
    /// appelé, l'entrée est là.
    fn again(&mut self, key: CacheKey) -> Result<PathBuf, Error> {
        self.cache.get_or_create(key, |path| {
            Err(Error::Unsupported {
                path: path.to_path_buf(),
                reason: "producteur appelé sur une entrée présente".to_owned(),
            })
        })
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

/// Fréquence, canaux et codec du premier flux audio de `path`, par le
/// vrai ffprobe : `pcm_s16le,16000,1`.
fn probe_audio(path: &Path) -> Result<String, Box<dyn StdError>> {
    let output = process::Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
        .arg("stream=codec_name,sample_rate,channels")
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[test]
fn the_audio_extract_is_written_where_the_cache_says_and_served_without_ffmpeg() -> TestResult {
    let Some(mut bench) = bench("audio", "testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let spec = AudioSpec {
        sample_rate: NonZeroU32::new(16_000).ok_or("fréquence nulle")?,
        channels: NonZeroU8::MIN,
        format: AudioFormat::Wav,
    };
    let key = bench.key(CacheCategory::Audio { spec });
    let extractor = FfmpegAudioExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(60));
    let entry = bench.entry.clone();
    let path = bench.cache.get_or_create(key, |path| {
        extractor.write_audio(AudioSource::from(&entry), spec, path)
    })?;
    assert!(path.ends_with(Path::new(&entry.fingerprint.to_string()).join("audio-16000-1.wav")));
    assert_eq!(probe_audio(&path)?, "pcm_s16le,16000,1");
    assert_eq!(bench.again(key)?, path);
    assert_eq!(bench.cache.stats().entries, 1);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_strip_is_written_where_the_cache_says_and_served_without_ffmpeg() -> TestResult {
    let Some(mut bench) = bench("strip", "testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let count = NonZeroU8::new(3).ok_or("compte nul")?;
    let key = bench.key(CacheCategory::Strip {
        count,
        format: ThumbnailFormat::Png,
    });
    let thumbnailer = FfmpegThumbnailer::new(
        PathBuf::from("ffmpeg"),
        ThumbnailFormat::Png,
        Duration::from_secs(60),
    );
    let entry = bench.entry.clone();
    let path = bench
        .cache
        .get_or_create(key, |path| thumbnailer.write_strip(&entry, count, path))?;
    assert!(path.ends_with(Path::new(&entry.fingerprint.to_string()).join("strip-3.png")));
    assert!(fs::metadata(&path)?.len() > 0);
    assert_eq!(bench.again(key)?, path);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_peaks_are_written_where_the_cache_says_and_read_back_equal() -> TestResult {
    let Some(mut bench) = bench("peaks", "sine-440-10s.wav")? else {
        return Ok(());
    };
    let buckets = NonZeroUsize::new(20).ok_or("zéro seau")?;
    let key = bench.key(CacheCategory::Waveform {
        range: None,
        buckets,
    });
    let extractor = FfmpegWaveformExtractor::new(PathBuf::from("ffmpeg"), Duration::from_secs(60));
    let entry = bench.entry.clone();
    let computed = extractor.waveform(AudioSource::from(&entry), None, buckets)?;
    let path = bench.cache.get_or_create(key, |path| {
        write_peaks(
            path,
            &extractor.waveform(AudioSource::from(&entry), None, buckets)?,
        )
    })?;
    assert!(
        path.ends_with(Path::new(&entry.fingerprint.to_string()).join("waveform-all-20.peaks"))
    );
    let read = read_peaks(&path)?;
    assert_eq!(read.len(), 20);
    assert_eq!(read, computed, "le fichier rend ce que ffmpeg a rendu");
    assert_eq!(read_peaks(&bench.again(key)?)?, computed);
    bench.cleanup()?;
    Ok(())
}
