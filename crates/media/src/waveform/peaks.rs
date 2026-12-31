//! La forme écrite des pics : ce que le cache garde sous
//! [`crate::CacheCategory::Waveform`], extension `.peaks`.
//!
//! ```json
//! {"version":1,"peaks":[{"min":-0.125,"max":0.125,"rms":0.0883},…]}
//! ```
//!
//! Du JSON, pas un binaire à en-tête. Celui qui lit est le serveur MCP,
//! qui rend les pics à l'agent en résultat d'outil structuré
//! (docs/INGENIERIE.md § 2.6) — du JSON, donc : le fichier se relit par
//! `derive`, sans parseur maison ni format à documenter à part, et une
//! entrée du cache se lit à l'œil quand on cherche pourquoi un silence n'a
//! pas été vu. Le poids ne pèse rien à cette échelle : un pic tient en
//! cinquante octets, mille seaux en cinquante kilo-octets, et le cache le
//! compte comme le reste. Un `f32` fait l'aller-retour exact : `serde_json`
//! écrit le plus court décimal qui redonne le même flottant.
//!
//! `version` en tête, comme `cache.json` : un fichier d'une autre version
//! se dit par son numéro, pas par un champ inconnu ; et un champ inconnu
//! est refusé, comme partout dans le crate. Un `.peaks` qui ne se lit pas
//! est [`Error::Unreadable`] : le cache le reproduit à la demande
//! suivante si l'appelant le retire ([`crate::DiskCache::remove`]).

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::Error;

use super::Peak;

/// Le fichier `.peaks` tel qu'il s'écrit et se lit.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    peaks: Vec<Peak>,
}

impl File {
    /// La forme que ce code écrit et lit ; une autre est illisible.
    const VERSION: u32 = 1;
}

/// Écrit `peaks` en `path`, dans la forme ci-dessus : ce que le cache
/// fait produire sous [`crate::CacheCategory::Waveform`].
///
/// # Errors
///
/// [`Error::Unwritable`] si `path` ne s'écrit pas.
pub fn write_peaks(path: &Path, peaks: &[Peak]) -> Result<(), Error> {
    let file = File {
        version: File::VERSION,
        peaks: peaks.to_vec(),
    };
    serde_json::to_vec(&file)
        .map_err(invalid)
        .and_then(|bytes| fs::write(path, bytes))
        .map_err(|source| Error::Unwritable {
            path: path.to_path_buf(),
            source,
        })
}

/// Les pics écrits en `path` par le cache, dans l'ordre des seaux.
///
/// # Errors
///
/// [`Error::NotFound`] si `path` ne désigne rien ; [`Error::Unreadable`]
/// s'il ne se lit pas, n'est pas du JSON de cette forme, ou d'une autre
/// version que celle que ce code écrit.
pub fn read_peaks(path: &Path) -> Result<Vec<Peak>, Error> {
    let bytes = fs::read(path).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound {
            Error::NotFound {
                path: path.to_path_buf(),
            }
        } else {
            unreadable(path, source)
        }
    })?;
    let file: File =
        serde_json::from_slice(&bytes).map_err(|source| unreadable(path, invalid(source)))?;
    if file.version != File::VERSION {
        return Err(unreadable(
            path,
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "pics en version {}, ce code lit la version {}",
                    file.version,
                    File::VERSION
                ),
            ),
        ));
    }
    Ok(file.peaks)
}

fn unreadable(path: &Path, source: io::Error) -> Error {
    Error::Unreadable {
        path: path.to_path_buf(),
        source,
    }
}

fn invalid(source: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, source)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::path::PathBuf;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Un dossier par test, dans le dossier temporaire du système : deux
    // tests ne se marchent pas dessus.
    fn temp_dir(name: &str) -> io::Result<PathBuf> {
        let dir =
            std::env::temp_dir().join(format!("svarog-media-peaks-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn peak(min: f32, max: f32, rms: f32) -> Peak {
        Peak { min, max, rms }
    }

    #[test]
    fn the_written_form_is_versioned_json_and_reads_back_exactly() -> TestResult {
        let dir = temp_dir("round-trip")?;
        let path = dir.join("waveform-all-2.peaks");
        let peaks = [peak(-0.125, 0.125, 0.088_388_35), peak(-1.0, 1.5, 0.1)];
        write_peaks(&path, &peaks)?;
        assert_eq!(
            fs::read_to_string(&path)?,
            r#"{"version":1,"peaks":[{"min":-0.125,"max":0.125,"rms":0.08838835},{"min":-1.0,"max":1.5,"rms":0.1}]}"#
        );
        assert_eq!(read_peaks(&path)?, peaks);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_missing_file_is_not_found_and_another_version_or_shape_is_unreadable() -> TestResult {
        let dir = temp_dir("refused")?;
        let path = dir.join("waveform-all-2.peaks");
        assert!(matches!(read_peaks(&path), Err(Error::NotFound { .. })));
        for content in [
            r#"{"version":2,"peaks":[]}"#,
            r#"{"version":1,"peaks":[{"min":0.0,"max":0.0}]}"#,
            r#"{"version":1,"peaks":[],"buckets":2}"#,
            "pas du json",
        ] {
            fs::write(&path, content)?;
            let refused = read_peaks(&path);
            assert!(
                matches!(&refused, Err(Error::Unreadable { path: refused, .. }) if *refused == path),
                "{content} : {refused:?}"
            );
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
