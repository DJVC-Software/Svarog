//! Empreinte d'un média sur de vrais fichiers : deux copies, une
//! troncature, un petit fichier, un absent (docs/INGENIERIE.md § 3.5).
//! Le contenu est un flux pseudo-aléatoire déterministe, écrit par le test ;
//! rien de binaire dans le dépôt.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::PathBuf;

use svarog_media::{Error, MediaFingerprint, fingerprint};
use svarog_timeline::Timecode;

type TestResult = Result<(), Box<dyn StdError>>;

const MEBIBYTE: usize = 1 << 20;

// Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
const EMPTY_DIGEST: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-media-fingerprint-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// xorshift64 : `len` octets qui ne se répètent pas, les mêmes à chaque
// exécution, pour que tête, milieu et queue diffèrent tous.
fn content(len: usize) -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            // Le bas de l'état suffit : on veut du bruit, pas du hasard.
            state.to_le_bytes()[0]
        })
        .collect()
}

fn ninety_seconds() -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(90, 1)?)
}

fn write(dir: &std::path::Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = dir.join(name);
    fs::write(&path, bytes)?;
    Ok(path)
}

#[test]
fn two_copies_of_the_same_file_share_a_fingerprint_and_a_name() -> TestResult {
    let dir = temp_dir("copies")?;
    let original = write(&dir, "original.bin", &content(3 * MEBIBYTE))?;
    let copy = dir.join("elsewhere.bin");
    fs::copy(&original, &copy)?;
    let first = fingerprint(&original, ninety_seconds()?)?;
    let second = fingerprint(&copy, ninety_seconds()?)?;
    assert_eq!(first, second);
    assert_eq!(first.to_string(), second.to_string());
    assert_eq!(first.size, u64::try_from(3 * MEBIBYTE)?);
    assert_ne!(first.head, first.tail, "les deux bouts diffèrent");
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn truncating_the_last_byte_changes_the_fingerprint() -> TestResult {
    let dir = temp_dir("truncated")?;
    let bytes = content(3 * MEBIBYTE);
    let whole = write(&dir, "whole.bin", &bytes)?;
    let truncated = write(&dir, "truncated.bin", &bytes[..bytes.len() - 1])?;
    let first = fingerprint(&whole, ninety_seconds()?)?;
    let second = fingerprint(&truncated, ninety_seconds()?)?;
    assert_ne!(first, second);
    assert_ne!(first.to_string(), second.to_string());
    assert_eq!(first.size, second.size + 1);
    assert_eq!(first.head, second.head, "la tête n'a pas bougé");
    assert_ne!(first.tail, second.tail, "la queue a glissé d'un octet");
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_change_in_the_middle_of_a_large_file_is_not_seen() -> TestResult {
    let dir = temp_dir("middle")?;
    let mut bytes = content(3 * MEBIBYTE);
    let intact = write(&dir, "intact.bin", &bytes)?;
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xFF;
    let altered = write(&dir, "altered.bin", &bytes)?;
    // Le prix documenté de ne lire que les bouts : même taille, même durée,
    // mêmes deux mébioctets aux extrémités, même média.
    assert_eq!(
        fingerprint(&intact, ninety_seconds()?)?,
        fingerprint(&altered, ninety_seconds()?)?
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_file_smaller_than_a_mebibyte_is_hashed_whole_at_both_ends() -> TestResult {
    let dir = temp_dir("small")?;
    let small = write(&dir, "small.bin", &content(1000))?;
    let empty = write(&dir, "empty.bin", b"")?;
    let print = fingerprint(&small, ninety_seconds()?)?;
    assert_eq!(print.size, 1000);
    assert_eq!(print.head, print.tail);
    let print = fingerprint(&empty, ninety_seconds()?)?;
    assert_eq!(print.size, 0);
    assert_eq!(print.head.to_string(), EMPTY_DIGEST);
    assert_eq!(print.tail.to_string(), EMPTY_DIGEST);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn the_probed_duration_is_part_of_the_fingerprint() -> TestResult {
    let dir = temp_dir("duration")?;
    let file = write(&dir, "clip.bin", &content(1000))?;
    let ninety = fingerprint(&file, ninety_seconds()?)?;
    let hundred = fingerprint(&file, Timecode::new(100, 1)?)?;
    assert_ne!(ninety, hundred);
    assert_ne!(ninety.to_string(), hundred.to_string());
    assert_eq!(
        MediaFingerprint {
            duration: ninety.duration,
            ..hundred
        },
        ninety
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_missing_file_is_not_found() -> TestResult {
    let dir = temp_dir("missing")?;
    let missing = dir.join("nowhere.mp4");
    let result = fingerprint(&missing, ninety_seconds()?);
    assert!(
        matches!(&result, Err(Error::NotFound { path }) if *path == missing),
        "{result:?}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_directory_exists_but_is_unreadable() -> TestResult {
    let dir = temp_dir("directory")?;
    let result = fingerprint(&dir, ninety_seconds()?);
    assert!(
        matches!(&result, Err(Error::Unreadable { path, .. }) if *path == dir),
        "{result:?}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}
