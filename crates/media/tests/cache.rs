//! Le cache disque sur de vrais fichiers, sans ffmpeg : le producteur
//! écrit des octets. Ce que le ticket exige — plafond de 10 Mo, trois
//! entrées de 4 Mo, la première évincée ; une production interrompue qui
//! laisse l'index intact — et ce qui l'entoure : relecture de l'index par
//! un second cache, fichier disparu sous l'index, retrait. Ce que le cache
//! ramasse sur le disque (provisoires, dossiers vides, index illisible) et
//! le coût d'un accès sont dans `cache_housekeeping.rs`. Un dossier par
//! test dans le dossier temporaire du système.

use std::cell::Cell;
use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use svarog_media::{CacheCategory, CacheKey, CacheStats, DiskCache, Error, MediaFingerprint};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

// Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// Le plafond du ticket, et la taille de ses proxys : trois ne tiennent pas.
const CAP: u64 = 10_000_000;
const PROXY_BYTES: usize = 4_000_000;

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-media-cache-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Un média par `size` : des empreintes distinctes, aux mêmes condensés.
fn proxy_of(size: u64) -> Result<CacheKey, Box<dyn StdError>> {
    Ok(CacheKey {
        fingerprint: MediaFingerprint {
            size,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(90, 1)?,
        },
        category: CacheCategory::Proxy { max_height: 540 },
    })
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

#[test]
fn a_miss_produces_the_file_under_the_fingerprint_and_a_hit_does_not_reproduce() -> TestResult {
    let root = temp_dir("hit")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let key = proxy_of(1)?;
    let path = cache.get_or_create(key, zeros(10))?;
    assert_eq!(
        path,
        root.join(key.fingerprint.to_string()).join("proxy-540.mp4")
    );
    assert_eq!(fs::metadata(&path)?.len(), 10);
    assert_eq!(cache.get_or_create(key, never)?, path);
    assert_eq!(cache.stats(), stats(1, 10));
    assert!(root.join("cache.json").is_file(), "l'index est écrit");
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_ten_megabyte_cap_evicts_the_least_recently_used_of_three_four_megabyte_entries() -> TestResult
{
    let root = temp_dir("evict")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let first = cache.get_or_create(proxy_of(1)?, zeros(PROXY_BYTES))?;
    let second = cache.get_or_create(proxy_of(2)?, zeros(PROXY_BYTES))?;
    assert_eq!(cache.stats(), stats(2, 8_000_000));
    let third = cache.get_or_create(proxy_of(3)?, zeros(PROXY_BYTES))?;
    assert!(
        !first.exists(),
        "le premier proxy, au plus ancien accès, est évincé"
    );
    assert!(second.is_file());
    assert!(third.is_file());
    assert_eq!(cache.stats(), stats(2, 8_000_000));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_hit_makes_an_entry_recent_and_spares_it_from_eviction() -> TestResult {
    let root = temp_dir("lru")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let first = cache.get_or_create(proxy_of(1)?, zeros(PROXY_BYTES))?;
    let second = cache.get_or_create(proxy_of(2)?, zeros(PROXY_BYTES))?;
    cache.get_or_create(proxy_of(1)?, never)?;
    cache.get_or_create(proxy_of(3)?, zeros(PROXY_BYTES))?;
    assert!(first.is_file(), "demandé en dernier, le premier reste");
    assert!(!second.exists(), "le deuxième est devenu le moins récent");
    assert_eq!(cache.stats(), stats(2, 8_000_000));
    fs::remove_dir_all(root)?;
    Ok(())
}

/// Un producteur qui écrit, puis échoue : ce que ffmpeg tué par le délai
/// laisse derrière lui.
fn interrupted(path: &Path) -> Result<(), Error> {
    zeros(PROXY_BYTES)(path)?;
    Err(Error::Timeout {
        path: path.to_path_buf(),
    })
}

#[test]
fn an_interrupted_production_leaves_the_index_intact_and_no_temporary_file() -> TestResult {
    let root = temp_dir("interrupted")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    cache.get_or_create(proxy_of(1)?, zeros(10))?;
    let key = proxy_of(2)?;
    let refused = cache.get_or_create(key, interrupted);
    assert!(matches!(refused, Err(Error::Timeout { .. })), "{refused:?}");
    assert_eq!(cache.stats(), stats(1, 10));
    assert!(
        !root.join(key.fingerprint.to_string()).exists(),
        "rien ne reste, ni provisoire, ni entrée, ni dossier"
    );
    assert_eq!(
        DiskCache::new(root.clone(), CAP)?.stats(),
        stats(1, 10),
        "l'index sur le disque n'a pas bougé"
    );
    let calls = Cell::new(0);
    cache.get_or_create(key, |path| {
        calls.set(calls.get() + 1);
        zeros(5)(path)
    })?;
    assert_eq!(
        calls.get(),
        1,
        "la clé interrompue est absente, elle se produit"
    );
    assert_eq!(cache.stats(), stats(2, 15));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn the_index_is_read_back_by_a_new_cache_on_the_same_root() -> TestResult {
    let root = temp_dir("reopen")?;
    let (first, second) = {
        let mut cache = DiskCache::new(root.clone(), CAP)?;
        (
            cache.get_or_create(proxy_of(1)?, zeros(PROXY_BYTES))?,
            cache.get_or_create(proxy_of(2)?, zeros(PROXY_BYTES))?,
        )
    };
    let mut reopened = DiskCache::new(root.clone(), CAP)?;
    assert_eq!(reopened.stats(), stats(2, 8_000_000));
    assert_eq!(reopened.get_or_create(proxy_of(2)?, never)?, second);
    reopened.get_or_create(proxy_of(3)?, zeros(PROXY_BYTES))?;
    assert!(!first.exists(), "l'ordre d'accès a survécu à la relecture");
    assert!(second.is_file());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_lowered_cap_applies_when_the_cache_is_reopened() -> TestResult {
    let root = temp_dir("lowered")?;
    let (first, second) = {
        let mut cache = DiskCache::new(root.clone(), CAP)?;
        (
            cache.get_or_create(proxy_of(1)?, zeros(PROXY_BYTES))?,
            cache.get_or_create(proxy_of(2)?, zeros(PROXY_BYTES))?,
        )
    };
    let reopened = DiskCache::new(root.clone(), 5_000_000)?;
    assert_eq!(reopened.stats(), stats(1, 4_000_000));
    assert!(!first.exists());
    assert!(second.is_file());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn an_entry_whose_file_vanished_is_produced_again() -> TestResult {
    let root = temp_dir("vanished")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let key = proxy_of(1)?;
    let path = cache.get_or_create(key, zeros(10))?;
    fs::remove_file(&path)?;
    let calls = Cell::new(0);
    let again = cache.get_or_create(key, |path| {
        calls.set(calls.get() + 1);
        zeros(20)(path)
    })?;
    assert_eq!(again, path);
    assert_eq!(calls.get(), 1);
    assert_eq!(fs::metadata(&path)?.len(), 20);
    assert_eq!(cache.stats(), stats(1, 20));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn remove_deletes_the_file_and_forgets_the_entry() -> TestResult {
    let root = temp_dir("remove")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let key = proxy_of(1)?;
    let path = cache.get_or_create(key, zeros(10))?;
    cache.get_or_create(proxy_of(2)?, zeros(5))?;
    cache.remove(key)?;
    assert!(!path.exists());
    assert_eq!(cache.stats(), stats(1, 5));
    cache.remove(key)?;
    assert_eq!(DiskCache::new(root.clone(), CAP)?.stats(), stats(1, 5));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn a_producer_that_writes_nothing_is_refused_and_nothing_is_indexed() -> TestResult {
    let root = temp_dir("nothing")?;
    let mut cache = DiskCache::new(root.clone(), CAP)?;
    let refused = cache.get_or_create(proxy_of(1)?, |_| Ok(()));
    assert!(
        matches!(&refused, Err(Error::Unwritable { path, .. })
            if path.ends_with("proxy-540.tmp.mp4")),
        "{refused:?}"
    );
    assert_eq!(cache.stats(), stats(0, 0));
    fs::remove_dir_all(root)?;
    Ok(())
}
