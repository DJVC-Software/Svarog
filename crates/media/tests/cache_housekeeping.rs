//! Ce que le cache disque fait de son disque en dehors des entrées : les
//! provisoires et les dossiers vides qu'il ramasse, l'index qu'il ne lit
//! plus et ce qu'il en fait, et le coût d'un accès à une entrée présente,
//! chronométré. Les entrées elles-mêmes — production, plafond, éviction,
//! retrait — sont dans `cache.rs`. Un dossier par test dans le dossier
//! temporaire du système, sans ffmpeg.
//!
//! Chaque accès à une entrée présente est chronométré et consigné dans
//! `target/perf/media-cache.log` (minimum et médiane) : le budget
//! `preview_frame` cache chaud (< 50 ms, docs/INGENIERIE.md § 4.2) passe
//! par un tel accès, et l'index se réécrit à chacun.

use std::error::Error as StdError;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use svarog_media::{
    CacheCategory, CacheKey, CacheStats, DiskCache, Error, MediaFingerprint, ThumbnailFormat,
};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

// Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// Le plafond du ticket, et la taille de ses proxys : trois ne tiennent pas.
const CAP: u64 = 10_000_000;
const PROXY_BYTES: usize = 4_000_000;

/// Accès chronométrés par mesure : assez pour que le minimum soit le
/// plancher du poste et la médiane ce qu'un poste chargé voit.
const HIT_SAMPLES: usize = 200;

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-cache-housekeeping-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Un média par `size` : des empreintes distinctes, aux mêmes condensés.
fn fingerprint_of(size: u64) -> Result<MediaFingerprint, Box<dyn StdError>> {
    Ok(MediaFingerprint {
        size,
        head: EMPTY.parse()?,
        tail: EMPTY.parse()?,
        duration: Timecode::new(90, 1)?,
    })
}

fn proxy_of(size: u64) -> Result<CacheKey, Box<dyn StdError>> {
    Ok(CacheKey {
        fingerprint: fingerprint_of(size)?,
        category: CacheCategory::Proxy { max_height: 540 },
    })
}

/// La vignette du même média que `proxy_of(size)` : même dossier.
fn thumb_of(size: u64) -> Result<CacheKey, Box<dyn StdError>> {
    Ok(CacheKey {
        fingerprint: fingerprint_of(size)?,
        category: CacheCategory::Thumbnail {
            format: ThumbnailFormat::WebP,
        },
    })
}

/// Le dossier d'empreinte de `key` sous `root`.
fn dir_of(root: &Path, key: CacheKey) -> PathBuf {
    root.join(key.fingerprint.to_string())
}

/// Un producteur qui écrit `len` octets nuls au chemin reçu.
fn zeros(len: usize) -> impl FnOnce(&Path) -> Result<(), Error> {
    move |path| {
        fs::write(path, vec![0; len]).map_err(|source| Error::Unwritable {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Un producteur qui ne doit pas être appelé : l'entrée est censée être là.
fn never(path: &Path) -> Result<(), Error> {
    Err(Error::Unsupported {
        path: path.to_path_buf(),
        reason: "producteur appelé sur une entrée présente".to_owned(),
    })
}

fn stats(entries: usize, bytes: u64) -> CacheStats {
    CacheStats { entries, bytes }
}

/// Une ligne par mesure : opération, nombre d'accès, minimum, médiane.
fn record_hit_cost(samples: &mut [Duration]) -> Result<(), Box<dyn StdError>> {
    samples.sort_unstable();
    let (Some(min), Some(median)) = (samples.first(), samples.get(samples.len() / 2)) else {
        return Err("aucune mesure".into());
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/perf");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("media-cache.log"))?;
    writeln!(
        log,
        "get_or_create hit\tn = {}\tmin {} µs\tmédiane {} µs",
        samples.len(),
        min.as_micros(),
        median.as_micros()
    )?;
    Ok(())
}

#[test]
fn a_hit_returns_the_same_path_each_time_and_its_cost_is_recorded() -> TestResult {
    let root = temp_dir("hit-cost")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let key = proxy_of(1)?;
    let path = cache.get_or_create(key, zeros(10))?;
    let mut samples = Vec::with_capacity(HIT_SAMPLES);
    for _ in 0..HIT_SAMPLES {
        let started = Instant::now();
        let hit = cache.get_or_create(key, never)?;
        samples.push(started.elapsed());
        assert_eq!(hit, path);
    }
    assert_eq!(cache.stats(), stats(1, 10));
    record_hit_cost(&mut samples)?;
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn temporaries_left_by_a_crash_are_swept_at_open_and_never_counted() -> TestResult {
    let root = temp_dir("temporaries")?;
    let (kept, orphan) = (proxy_of(1)?, proxy_of(2)?);
    let path = DiskCache::new(root.clone(), CAP)?.get_or_create(kept, zeros(10))?;
    // Ce qu'un moteur tombé pendant trois écritures laisse : un provisoire
    // à côté d'une entrée, un seul dans son dossier, et celui de l'index.
    fs::write(dir_of(&root, kept).join("proxy-540.tmp.mp4"), [0; 3])?;
    fs::create_dir_all(dir_of(&root, orphan))?;
    fs::write(dir_of(&root, orphan).join("proxy-540.tmp.mp4"), [0; 3])?;
    fs::write(root.join("cache.tmp.json"), b"{")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    assert_eq!(
        cache.stats(),
        stats(1, 10),
        "un provisoire n'est pas une entrée"
    );
    assert!(!dir_of(&root, kept).join("proxy-540.tmp.mp4").exists());
    assert!(!dir_of(&root, orphan).exists(), "vidé, le dossier s'en va");
    assert!(!root.join("cache.tmp.json").exists());
    assert_eq!(cache.get_or_create(kept, never)?, path);
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn eviction_and_removal_leave_no_empty_fingerprint_directory() -> TestResult {
    let root = temp_dir("empty-dirs")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    cache.get_or_create(proxy_of(1)?, zeros(PROXY_BYTES))?;
    cache.get_or_create(proxy_of(2)?, zeros(PROXY_BYTES))?;
    cache.get_or_create(thumb_of(2)?, zeros(10))?;
    cache.get_or_create(proxy_of(3)?, zeros(PROXY_BYTES))?;
    assert_eq!(cache.stats(), stats(3, 8_000_010));
    assert!(
        !dir_of(&root, proxy_of(1)?).exists(),
        "seule entrée de son média, le premier proxy évincé emporte son dossier"
    );
    cache.remove(proxy_of(2)?)?;
    assert!(
        dir_of(&root, proxy_of(2)?).is_dir(),
        "la vignette du deuxième média y est encore"
    );
    cache.remove(thumb_of(2)?)?;
    assert!(!dir_of(&root, proxy_of(2)?).exists());
    assert_eq!(cache.stats(), stats(1, PROXY_BYTES as u64));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_corrupt_or_foreign_version_index_restarts_the_cache_empty_and_deletes_its_files() -> TestResult
{
    for (name, index) in [
        ("corrupt", r#"{"clock":"#),
        ("foreign", r#"{"version":2,"clock":0,"entries":{}}"#),
    ] {
        let root = temp_dir(name)?;
        let (first, second) = {
            let mut cache = DiskCache::new(root.clone(), CAP)?;
            (
                cache.get_or_create(proxy_of(1)?, zeros(10))?,
                cache.get_or_create(thumb_of(2)?, zeros(10))?,
            )
        };
        // Ce qui n'est pas au cache, sous une racine mal choisie, reste.
        fs::create_dir_all(root.join("Projets"))?;
        fs::write(root.join("Projets").join("notes.txt"), b"x")?;
        fs::write(root.join("notes.txt"), b"x")?;
        fs::write(root.join("cache.json"), index)?;
        let mut cache = DiskCache::new(root.clone(), CAP)?;
        assert_eq!(cache.stats(), stats(0, 0), "{name}");
        assert!(
            !first.exists(),
            "{name} : le proxy est effacé avec son dossier"
        );
        assert!(!second.exists(), "{name} : la vignette aussi");
        assert!(!dir_of(&root, proxy_of(1)?).exists(), "{name}");
        assert!(root.join("Projets").join("notes.txt").is_file(), "{name}");
        assert!(root.join("notes.txt").is_file(), "{name}");
        assert_eq!(
            DiskCache::new(root.clone(), CAP)?.stats(),
            stats(0, 0),
            "{name} : l'index réécrit se relit"
        );
        cache.get_or_create(proxy_of(1)?, zeros(20))?;
        assert_eq!(cache.stats(), stats(1, 20), "{name} : le cache repart");
        fs::remove_dir_all(root)?;
    }
    Ok(())
}
