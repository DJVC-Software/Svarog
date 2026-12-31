//! La provenance d'une extension installée : d'où elle vient, pour la
//! mettre à jour et pour la montrer avant de l'activer.
//!
//! **Elle s'écrit à côté du manifeste, jamais dedans** : `extension.toml`
//! est le fichier de l'auteur, et son empreinte est celle que
//! l'utilisateur approuve (ADR 0019). La provenance change à chaque
//! installation sans toucher à l'activation.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::error::InstallError;
use super::source::Source;

/// Le fichier de la provenance, dans le dossier d'une extension ; caché,
/// pour ne pas se mêler aux fichiers de l'auteur.
pub const ORIGIN: &str = ".svarog-origin.json";
/// Le plus gros fichier de provenance lu.
const ORIGIN_MAX: u64 = 16 * 1024;

/// D'où vient une extension installée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "source", rename_all = "lowercase")]
pub enum Origin {
    /// Copiée d'un dossier du poste.
    Folder(String),
    /// Extraite d'une archive du poste.
    Archive(String),
    /// Clonée d'un dépôt Git.
    Git(String),
    /// Un exemple livré avec Svarog.
    Example(String),
}

impl Origin {
    /// La provenance gardée dans `dir` ; aucune si elle manque ou ne se
    /// lit pas, comme pour une extension posée à la main.
    #[must_use]
    pub fn read(dir: &Path) -> Option<Self> {
        let path = dir.join(ORIGIN);
        let small = fs::metadata(&path).is_ok_and(|meta| meta.len() <= ORIGIN_MAX);
        let bytes = fs::read(&path).ok().filter(|_| small)?;
        serde_json::from_slice(&bytes).ok()
    }

    /// La provenance, écrite dans `dir`.
    pub(crate) fn write(&self, dir: &Path) -> Result<(), InstallError> {
        let path = dir.join(ORIGIN);
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| InstallError::Archive(error.to_string()))?;
        fs::write(&path, bytes).map_err(InstallError::io(path))
    }

    /// La provenance de ce que `source` installe.
    pub(crate) fn of(source: &Source) -> Self {
        match source {
            Source::Folder(path) => Self::Folder(path.display().to_string()),
            Source::Archive(path) => Self::Archive(path.display().to_string()),
            Source::Git(address) => Self::Git(address.clone()),
            Source::Example(name) => Self::Example(name.clone()),
        }
    }

    /// La source d'où la réinstaller.
    #[must_use]
    pub fn source(&self) -> Source {
        match self {
            Self::Folder(path) => Source::Folder(path.into()),
            Self::Archive(path) => Source::Archive(path.into()),
            Self::Git(address) => Source::Git(address.clone()),
            Self::Example(name) => Source::Example(name.clone()),
        }
    }

    /// La provenance en une ligne, telle que Réglages et `list` la
    /// montrent.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Folder(path) => format!("dossier {path}"),
            Self::Archive(path) => format!("archive {path}"),
            Self::Git(address) => format!("dépôt Git {address}"),
            Self::Example(name) => format!("exemple « {name} » livré avec Svarog"),
        }
    }
}
