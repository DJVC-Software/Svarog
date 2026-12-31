//! Les binaires trouvés, en deux temps : les chercher, puis les
//! interroger. Entre les deux, un appelant qui a gardé ce qu'une
//! interrogation passée a lu (SV-417) peut le rendre en [`Parts`] sans
//! relancer ffmpeg ; la vérification est la même dans les deux cas.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svarog_platform::config::Config;

use super::catalog::parse_catalog;
use super::locate::Search;
use super::{Error, FfmpegBinaries, MIN_VERSION, REQUIRED_FILTERS, Version, stdout_of};

/// Ce qu'une interrogation de ffmpeg a lu, tel qu'il se garde.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parts {
    /// Chemin de `ffmpeg`.
    pub ffmpeg: PathBuf,
    /// Chemin de `ffprobe`, dans le même répertoire.
    pub ffprobe: PathBuf,
    /// Version lue dans `ffmpeg -version`.
    pub version: Version,
    /// Catalogue `ffmpeg -filters`.
    pub filters: BTreeSet<String>,
    /// Catalogue `ffmpeg -encoders`.
    pub encoders: BTreeSet<String>,
}

impl FfmpegBinaries {
    /// Cherche `ffmpeg` et `ffprobe` ensemble, sans rien lancer : d'abord
    /// dans `SVAROG_FFMPEG_DIR`, puis dans le `PATH`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si aucun répertoire ne porte les deux binaires.
    pub fn locate(config: &Config) -> Result<(PathBuf, PathBuf), Error> {
        Search::from_env(config).locate()
    }

    /// Interroge `ffmpeg` : version, puis catalogues, et les vérifie.
    ///
    /// # Errors
    ///
    /// Celles de [`FfmpegBinaries::discover`], sauf [`Error::NotFound`].
    pub async fn probe(ffmpeg: PathBuf, ffprobe: PathBuf) -> Result<Self, Error> {
        let version = Version::from_banner(&stdout_of(&ffmpeg, &["-version"]).await?)?;
        refuse_old(version)?;
        let filters = parse_catalog(&stdout_of(&ffmpeg, &["-hide_banner", "-filters"]).await?);
        refuse_missing(&filters)?;
        let encoders = parse_catalog(&stdout_of(&ffmpeg, &["-hide_banner", "-encoders"]).await?);
        let binaries = Self::from_parts(Parts {
            ffmpeg,
            ffprobe,
            version,
            filters,
            encoders,
        })?;
        tracing::info!(
            ffmpeg = %binaries.ffmpeg.display(),
            ffprobe = %binaries.ffprobe.display(),
            version = %binaries.version,
            filters = binaries.filters.len(),
            encoders = binaries.encoders.len(),
            "ffmpeg détecté"
        );
        Ok(binaries)
    }

    /// Les binaires que `parts` décrivent, vérifiés comme une
    /// interrogation les vérifie ; rien n'est lancé.
    ///
    /// # Errors
    ///
    /// [`Error::TooOld`] sous [`MIN_VERSION`], [`Error::MissingFilter`]
    /// pour le premier des [`REQUIRED_FILTERS`] absent.
    pub fn from_parts(parts: Parts) -> Result<Self, Error> {
        refuse_old(parts.version)?;
        refuse_missing(&parts.filters)?;
        Ok(Self {
            ffmpeg: parts.ffmpeg,
            ffprobe: parts.ffprobe,
            version: parts.version,
            filters: parts.filters,
            encoders: parts.encoders,
        })
    }

    /// Ce que l'interrogation a lu, à garder.
    #[must_use]
    pub fn parts(&self) -> Parts {
        Parts {
            ffmpeg: self.ffmpeg.clone(),
            ffprobe: self.ffprobe.clone(),
            version: self.version,
            filters: self.filters.clone(),
            encoders: self.encoders.clone(),
        }
    }
}

fn refuse_old(version: Version) -> Result<(), Error> {
    if version < MIN_VERSION {
        return Err(Error::TooOld {
            found: version,
            required: MIN_VERSION,
        });
    }
    Ok(())
}

fn refuse_missing(filters: &BTreeSet<String>) -> Result<(), Error> {
    match REQUIRED_FILTERS
        .iter()
        .find(|name| !filters.contains(**name))
    {
        Some(name) => Err(Error::MissingFilter {
            name: (*name).to_owned(),
        }),
        None => Ok(()),
    }
}
