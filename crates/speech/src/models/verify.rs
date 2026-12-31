//! Ce qui prouve qu'un fichier du magasin est le modèle de la table : sa
//! somme SHA-256, calculée au fil de l'eau sur ce qui s'écrit ou se relit,
//! et le marqueur `<fichier>.sha256` qui retient qu'elle l'a été.
//!
//! Recalculer la somme à chaque `ensure` a été mesuré (sha2 0.11, profil
//! release, fichier en cache disque, 15 septembre 2026) : 700 à 800 Mo/s,
//! soit 0,1 s pour `tiny` mais 2 s pour `medium` et 4 s pour `large-v3`,
//! plus depuis un disque froid — à payer avant chaque transcription. D'où
//! le marqueur, écrit une fois la somme vérifiée, au format de
//! `sha256sum` (`<hex>  <fichier>`) pour qu'un poste la revérifie de
//! l'extérieur. Un fichier est tenu pour vérifié quand son marqueur porte
//! la somme de la table et que sa taille est celle de la table ; sans
//! marqueur — copié à la main, ou l'arrêt est venu entre le renommage et
//! le marqueur — il est relu une fois, et marqué s'il est bon.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::port::ModelSize;

use super::catalog::Model;

/// Un mébioctet par lecture : assez pour que le condensé, pas l'appel,
/// domine.
const CHUNK: usize = 1024 * 1024;
/// Le suffixe du marqueur, après l'extension du modèle.
const MARKER_SUFFIX: &str = ".sha256";

/// `path` avec `suffix` ajouté après son extension : `ggml-tiny.bin` →
/// `ggml-tiny.bin.tmp`.
pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(suffix);
    PathBuf::from(name)
}

/// Le fichier présent en `path` est-il `model` ? Sans relecture quand
/// son marqueur porte la somme de la table et que sa taille est la
/// bonne ; relu et marqué sinon.
///
/// # Errors
///
/// [`Error::ModelUnreadable`] si le fichier ne se lit pas ;
/// [`Error::ModelRejected`] si sa somme n'est pas celle de la table, et
/// le fichier reste ; [`Error::OutputUnwritable`] si le marqueur ne
/// s'écrit pas.
pub(super) fn present(path: &Path, size: ModelSize, model: &Model) -> Result<(), Error> {
    let unreadable = |source: io::Error| Error::ModelUnreadable {
        path: path.to_path_buf(),
        detail: source.to_string(),
    };
    let bytes = fs::metadata(path).map_err(unreadable)?.len();
    if bytes == model.bytes && marker_says(path, model.sha256) {
        return Ok(());
    }
    let mut file = File::open(path).map_err(unreadable)?;
    let (found, _) = copy_hashing(&mut file, &mut io::sink()).map_err(unreadable)?;
    if found != model.sha256 {
        return Err(Error::ModelRejected {
            size,
            path: path.to_path_buf(),
            expected: model.sha256.to_owned(),
            found,
        });
    }
    record(path, &found)
}

/// Copie `reader` dans `sink` en calculant le SHA-256 au fil de l'eau ;
/// rend la somme en hexadécimal minuscule et les octets copiés.
///
/// # Errors
///
/// Celle de la lecture ou de l'écriture qui a échoué.
pub(super) fn copy_hashing(
    reader: &mut impl Read,
    sink: &mut impl Write,
) -> io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; CHUNK];
    let mut total = 0_u64;
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        sink.write_all(&chunk[..read])?;
        total += read as u64;
    }
    let hex = hasher
        .finalize()
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // `write!` sur une `String` ne peut pas échouer.
            let _ = write!(hex, "{byte:02x}");
            hex
        });
    Ok((hex, total))
}

/// Écrit le marqueur de `path` : `sha256` a été vérifiée sur ce fichier.
///
/// # Errors
///
/// [`Error::OutputUnwritable`] sur le marqueur.
pub(super) fn record(path: &Path, sha256: &str) -> Result<(), Error> {
    let marker = with_suffix(path, MARKER_SUFFIX);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    fs::write(&marker, format!("{sha256}  {name}\n")).map_err(|source| Error::OutputUnwritable {
        path: marker,
        detail: source.to_string(),
    })
}

/// Le marqueur de `path` porte-t-il `expected` ? Absent ou illisible, il
/// ne dit rien : le fichier sera relu.
fn marker_says(path: &Path, expected: &str) -> bool {
    fs::read_to_string(with_suffix(path, MARKER_SUFFIX))
        .ok()
        .and_then(|text| text.split_whitespace().next().map(str::to_owned))
        .is_some_and(|recorded| recorded == expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_of_abc_is_the_nist_vector_and_the_bytes_are_counted() -> io::Result<()> {
        let mut copied = Vec::new();
        let (hex, bytes) = copy_hashing(&mut &b"abc"[..], &mut copied)?;
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(bytes, 3);
        assert_eq!(copied, b"abc");
        Ok(())
    }

    #[test]
    fn a_stream_longer_than_a_chunk_is_hashed_whole() -> io::Result<()> {
        // Oracle indépendant : `head -c 1048577 /dev/zero | tr '\0' 'a' |
        // sha256sum` (coreutils 8.32), un mébioctet et un octet de `a`.
        let data = vec![b'a'; CHUNK + 1];
        let (hex, bytes) = copy_hashing(&mut &data[..], &mut io::sink())?;
        assert_eq!(
            hex,
            "4a3f0c0c213adea174f9a3d4c13177315b588bdb2e9c1012d3d0bf0453ca0f6a"
        );
        assert_eq!(bytes, CHUNK as u64 + 1);
        Ok(())
    }

    #[test]
    fn a_suffix_goes_after_the_extension() {
        assert_eq!(
            with_suffix(Path::new("models/ggml-tiny.bin"), ".tmp"),
            PathBuf::from("models/ggml-tiny.bin.tmp")
        );
    }
}
