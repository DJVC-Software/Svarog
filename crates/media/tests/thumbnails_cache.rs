//! Les vignettes sous le cache, sur les fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5) : la vignette et la bande écrites là où
//! [`DiskCache::get_or_create`] le dit, rendues telles quelles à la seconde
//! demande, sans processus ; et le format vient du catalogue des encodeurs
//! lu au démarrage. Les images rendues sont dans `thumbnails.rs`, les
//! refus dans `thumbnails_errors.rs`.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    BinariesError, CacheCategory, CacheKey, DiskCache, Error, FfmpegBinaries, FfmpegThumbnailer,
    FfprobeProber, MediaEntry, MediaIndex, ThumbnailFormat, Thumbnailer,
};
use svarog_platform::config::Config;
use svarog_timeline::IdGen;

type TestResult = Result<(), Box<dyn StdError>>;

/// Une image telle que ffprobe la voit : codec, largeur, hauteur.
type Probed = (String, u32, u32);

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

// Second oracle : `ffmpeg -encoders` liste-t-il `libwebp` ? Lu comme un
// texte, sans le parseur du crate.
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

/// Ce qu'un test a sous la main : l'entrée d'index d'une fixture, le
/// format que ffmpeg sait écrire, un cache et un dossier à lui.
struct Bench {
    entry: MediaEntry,
    format: ThumbnailFormat,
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
    let format = if webp_encoder_installed()? {
        ThumbnailFormat::WebP
    } else {
        ThumbnailFormat::Png
    };
    let root = temp_dir(test)?;
    Ok(Some(Bench {
        entry,
        format,
        cache: DiskCache::new(root.join("cache"), CAP)?,
        root,
    }))
}

impl Bench {
    /// Un générateur sur `ffmpeg`, dans le format du banc.
    fn thumbnailer(&self, ffmpeg: &str, timeout: Duration) -> FfmpegThumbnailer {
        FfmpegThumbnailer::new(PathBuf::from(ffmpeg), self.format, timeout)
    }

    /// La vignette de l'entrée par le cache, écrite par `thumbnailer` si
    /// elle n'y est pas : la composition du service d'import.
    fn thumbnail(&mut self, thumbnailer: &FfmpegThumbnailer) -> Result<PathBuf, Error> {
        let entry = self.entry.clone();
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Thumbnail {
                format: thumbnailer.format(),
            },
        };
        self.cache
            .get_or_create(key, |path| thumbnailer.write_thumbnail(&entry, path))
    }

    /// La bande de `count` vignettes par le cache, écrite par
    /// `thumbnailer` si elle n'y est pas.
    fn strip(
        &mut self,
        thumbnailer: &FfmpegThumbnailer,
        count: NonZeroU8,
    ) -> Result<PathBuf, Error> {
        let entry = self.entry.clone();
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Strip {
                count,
                format: thumbnailer.format(),
            },
        };
        self.cache
            .get_or_create(key, |path| thumbnailer.write_strip(&entry, count, path))
    }

    /// Codec attendu dans la sortie de ffprobe pour le format du banc.
    fn codec(&self) -> &'static str {
        match self.format {
            ThumbnailFormat::WebP => "webp",
            ThumbnailFormat::Png => "png",
        }
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-thumb-cache-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn count(n: u8) -> Result<NonZeroU8, String> {
    NonZeroU8::new(n).ok_or_else(|| "compte nul".to_owned())
}

/// Codec, largeur et hauteur de l'image en `path`, par le vrai ffprobe.
fn probe(path: &Path) -> Result<Probed, Box<dyn StdError>> {
    let output = process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height",
        ])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    let [codec, width, height] = text.trim().split(',').collect::<Vec<_>>()[..] else {
        return Err(format!("sortie de ffprobe inattendue : {text:?}").into());
    };
    Ok((codec.to_owned(), width.parse()?, height.parse()?))
}

#[test]
fn the_thumbnail_and_the_strip_are_written_where_the_cache_says_and_served_without_ffmpeg()
-> TestResult {
    let Some(mut bench) = bench("cached", "testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let count = count(3)?;
    let real = bench.thumbnailer("ffmpeg", Duration::from_secs(60));
    let thumb = bench.thumbnail(&real)?;
    let strip = bench.strip(&real, count)?;
    let print = bench.entry.fingerprint.to_string();
    let extension = bench.format.extension();
    assert!(
        thumb.ends_with(Path::new(&print).join(format!("thumb.{extension}"))),
        "{}",
        thumb.display()
    );
    assert!(
        strip.ends_with(Path::new(&print).join(format!("strip-3.{extension}"))),
        "{}",
        strip.display()
    );
    let written = (
        fs::metadata(&thumb)?.modified()?,
        fs::metadata(&strip)?.modified()?,
    );
    // Un ffmpeg qui n'existe pas : la seconde demande ne peut réussir que
    // sans le lancer.
    let absent = bench.thumbnailer("ffmpeg-absent", Duration::from_secs(1));
    assert_eq!(bench.thumbnail(&absent)?, thumb);
    assert_eq!(bench.strip(&absent, count)?, strip);
    assert_eq!(
        (
            fs::metadata(&thumb)?.modified()?,
            fs::metadata(&strip)?.modified()?
        ),
        written,
        "les fichiers n'ont pas été réécrits"
    );
    assert_eq!(bench.cache.stats().entries, 2);
    assert_eq!(probe(&thumb)?, (bench.codec().to_owned(), 320, 180));
    assert_eq!(probe(&strip)?, (bench.codec().to_owned(), 960, 180));
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_preferred_format_follows_the_encoder_catalogue() -> TestResult {
    if !ffmpeg_installed() {
        return Ok(());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    match runtime.block_on(FfmpegBinaries::discover(&Config::default())) {
        Ok(binaries) => {
            let expected = if webp_encoder_installed()? {
                ThumbnailFormat::WebP
            } else {
                ThumbnailFormat::Png
            };
            assert_eq!(ThumbnailFormat::preferred(&binaries), expected);
        }
        // Un ffmpeg trop ancien n'a pas de catalogue : rien à comparer.
        Err(BinariesError::TooOld { .. }) => {}
        Err(other) => return Err(other.into()),
    }
    Ok(())
}
