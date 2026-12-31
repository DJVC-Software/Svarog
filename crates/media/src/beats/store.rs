//! La forme écrite du rythme : ce que le cache garde sous
//! [`crate::CacheCategory::Beats`], extension `.beats`.
//!
//! ```json
//! {"version":1,"beats":{"period":"1/2","beats":["1/4",…],"bars":[…],"surges":[…]}}
//! ```
//!
//! Du JSON versionné, pour les raisons des pics (`waveform/peaks.rs`) : le
//! serveur le rend en JSON, il se relit par `derive`, et il se lit à
//! l'œil. Les instants s'écrivent comme le domaine les écrit, `"num/den"`.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::Error;

use super::Beats;

/// Le fichier `.beats` tel qu'il s'écrit et se lit.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    beats: Beats,
}

impl File {
    /// La forme que ce code écrit et lit ; une autre est illisible.
    const VERSION: u32 = 1;
}

/// Écrit `beats` en `path`, dans la forme ci-dessus.
///
/// # Errors
///
/// [`Error::Unwritable`] si `path` ne s'écrit pas.
pub fn write_beats(path: &Path, beats: &Beats) -> Result<(), Error> {
    let file = File {
        version: File::VERSION,
        beats: beats.clone(),
    };
    serde_json::to_vec(&file)
        .map_err(|source| io::Error::new(io::ErrorKind::InvalidData, source))
        .and_then(|bytes| fs::write(path, bytes))
        .map_err(|source| Error::Unwritable {
            path: path.to_path_buf(),
            source,
        })
}

/// Le rythme écrit en `path` par le cache.
///
/// # Errors
///
/// [`Error::NotFound`] si `path` ne désigne rien ; [`Error::Unreadable`]
/// s'il ne se lit pas, n'est pas du JSON de cette forme, ou d'une autre
/// version que celle que ce code écrit.
pub fn read_beats(path: &Path) -> Result<Beats, Error> {
    let unreadable = |source: io::Error| Error::Unreadable {
        path: path.to_path_buf(),
        source,
    };
    let bytes = fs::read(path).map_err(|source| {
        if source.kind() == io::ErrorKind::NotFound {
            Error::NotFound {
                path: path.to_path_buf(),
            }
        } else {
            unreadable(source)
        }
    })?;
    let file: File = serde_json::from_slice(&bytes)
        .map_err(|source| unreadable(io::Error::new(io::ErrorKind::InvalidData, source)))?;
    if file.version != File::VERSION {
        return Err(unreadable(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "rythme en version {}, ce code lit la version {}",
                file.version,
                File::VERSION
            ),
        )));
    }
    Ok(file.beats)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::Timecode;

    use super::super::Surge;
    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_written_form_is_versioned_json_and_reads_back_exactly() -> TestResult {
        let dir = std::env::temp_dir().join(format!("svarog-media-beats-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("beats.beats");
        let half = Timecode::new(1, 2)?;
        let beats = Beats {
            period: Some(half),
            beats: vec![Timecode::new(1, 4)?, Timecode::new(3, 4)?],
            bars: vec![Timecode::new(1, 4)?],
            surges: vec![Surge {
                at: Timecode::new(1, 4)?,
                strength: 450,
            }],
        };
        write_beats(&path, &beats)?;
        assert_eq!(
            fs::read_to_string(&path)?,
            r#"{"version":1,"beats":{"period":"1/2","beats":["1/4","3/4"],"bars":["1/4"],"surges":[{"at":"1/4","strength":450}]}}"#
        );
        assert_eq!(read_beats(&path)?, beats);
        fs::write(&path, r#"{"version":2,"beats":{}}"#)?;
        assert!(matches!(read_beats(&path), Err(Error::Unreadable { .. })));
        fs::remove_dir_all(dir)?;
        assert!(matches!(read_beats(&path), Err(Error::NotFound { .. })));
        Ok(())
    }
}
