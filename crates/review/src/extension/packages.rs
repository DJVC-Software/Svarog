//! Le catalogue des paquets (SV-529) : chaque fonction en plus de Svarog
//! se télécharge comme un paquet, à la demande, pour que le cœur reste
//! léger.
//!
//! **Un index et des archives** : `packages/index.json` liste chaque
//! paquet avec sa version, sa taille et l'empreinte SHA-256 de son
//! archive `.tar.gz`, jointe à une version GitHub du dépôt public. Rien
//! ne se lit au démarrage : seulement quand on ouvre le catalogue, ou
//! qu'on installe ou met à jour un paquet.
//!
//! **Une seule voie d'installation** : l'archive reçue est jugée ici
//! (taille, empreinte, version de Svarog), puis confiée au gestionnaire
//! de SV-511 comme toute archive (`install/archive.rs`). Elle arrive
//! éteinte, et l'activation montre ce qu'elle apporte.
//!
//! **`just paquets`** fabrique les archives et l'index depuis
//! `examples/extensions/` (`pack.rs`), sans rien publier.

mod error;
mod http;
mod index;
mod pack;
#[cfg(any(test, feature = "fixtures"))]
mod served;
mod version;

pub use error::PackageError;
use http::download;
pub use index::{Category, Index, Package};
pub use pack::{PackError, Packed, pack};
#[cfg(any(test, feature = "fixtures"))]
pub use served::Served;
pub use version::SVAROG;
pub(crate) use version::newer;

use super::catalog::digest;
use version::reaches;

/// L'index du dépôt public, lu tant qu'on n'en donne pas un autre.
pub const DEFAULT_INDEX: &str =
    "https://raw.githubusercontent.com/DJVC-Software/Svarog/main/packages/index.json";
/// Le plus gros index lu.
const INDEX_MAX: u64 = 1024 * 1024;

/// Le catalogue lu à une adresse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packages {
    index: String,
}

impl Default for Packages {
    fn default() -> Self {
        Self::new(DEFAULT_INDEX)
    }
}

impl Packages {
    /// Le catalogue dont l'index est à `index`.
    #[must_use]
    pub fn new(index: impl Into<String>) -> Self {
        Self {
            index: index.into(),
        }
    }

    /// L'adresse de l'index.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.index
    }

    /// L'index, téléchargé et jugé.
    ///
    /// # Errors
    ///
    /// [`PackageError`] dit ce qui a manqué : adresse, réseau, serveur ou
    /// index illisible.
    pub fn read(&self) -> Result<Index, PackageError> {
        let bytes = download(&self.index, INDEX_MAX)?;
        if bytes.len() as u64 > INDEX_MAX {
            return Err(PackageError::Index("plus d'un Mio".into()));
        }
        Index::parse(&bytes)
    }

    /// L'archive de `package`, téléchargée et vérifiée : la version de
    /// Svarog qu'il demande d'abord, puis la taille et l'empreinte
    /// annoncées.
    ///
    /// # Errors
    ///
    /// [`PackageError::TooOld`] avant tout téléchargement,
    /// [`PackageError::Size`] ou [`PackageError::Fingerprint`] pour une
    /// archive qui n'est pas celle du catalogue, et les erreurs du réseau.
    pub fn fetch(package: &Package) -> Result<Vec<u8>, PackageError> {
        if !reaches(SVAROG, &package.svarog) {
            return Err(PackageError::TooOld {
                name: package.name.clone(),
                needs: package.svarog.clone(),
                have: SVAROG.to_owned(),
            });
        }
        let bytes = download(&package.url, package.size)?;
        let got = bytes.len() as u64;
        if got != package.size {
            return Err(PackageError::Size {
                name: package.name.clone(),
                expected: package.size,
                got,
            });
        }
        if digest(&bytes) != package.sha256 {
            return Err(PackageError::Fingerprint(package.name.clone()));
        }
        Ok(bytes)
    }
}
