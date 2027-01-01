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

use super::super::packages::Packages;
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
    /// Un paquet du catalogue (SV-529).
    Package {
        /// Son nom dans le catalogue.
        name: String,
        /// Sa version installée.
        version: String,
        /// L'adresse de l'index d'où il vient, relu pour le mettre à jour.
        index: String,
    },
    /// Un exemple que Svarog embarquait avant SV-529 : il se met à jour
    /// depuis le paquet du même nom.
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

    /// La provenance de ce que `source` installe, un paquet venant du
    /// catalogue `packages`.
    pub(crate) fn of(source: &Source, packages: &Packages) -> Self {
        match source {
            Source::Folder(path) => Self::Folder(path.display().to_string()),
            Source::Archive(path) => Self::Archive(path.display().to_string()),
            Source::Git(address) => Self::Git(address.clone()),
            Source::Package(package) => Self::Package {
                name: package.name.clone(),
                version: package.version.clone(),
                index: packages.address().to_owned(),
            },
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
            Self::Package { name, version, .. } => {
                format!("paquet « {name} » {version} du catalogue")
            }
            Self::Example(name) => format!("exemple « {name} » d'une version précédente"),
        }
    }
}
