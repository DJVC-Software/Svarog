//! L'index du catalogue, `packages/index.json` : un paquet par entrée,
//! avec ce qu'il faut pour le montrer avant de le télécharger et pour
//! juger ce qui arrive.
//!
//! **Chaque entrée se juge à la lecture** : un nom qui ne serait pas un
//! nom de dossier, une empreinte qui n'a pas 64 chiffres hexadécimaux ou
//! une adresse hors https refusent tout l'index. Un catalogue à moitié
//! lisible est un catalogue qu'on ne croit pas.

use serde::{Deserialize, Serialize};

use super::error::PackageError;
use super::http::allowed;
use super::version::numbers;

/// La forme de l'index que ce Svarog lit.
pub const FORMAT: u32 = 1;

/// Où range le catalogue un paquet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    /// Couper, ranger, marquer.
    Montage,
    /// Le son.
    Son,
    /// L'image : effets, couleur.
    Image,
    /// Les titres et le texte.
    Titres,
    /// Les médias générés.
    Generation,
    /// La publication.
    Diffusion,
}

impl Category {
    /// Toutes, dans l'ordre où le catalogue les montre.
    pub const ALL: [Self; 6] = [
        Self::Montage,
        Self::Son,
        Self::Image,
        Self::Titres,
        Self::Generation,
        Self::Diffusion,
    ];

    /// Le nom montré.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Montage => "Montage",
            Self::Son => "Son",
            Self::Image => "Image",
            Self::Titres => "Titres",
            Self::Generation => "Génération",
            Self::Diffusion => "Diffusion",
        }
    }
}

/// Un paquet du catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    /// Le nom de l'extension, celui de son dossier.
    pub name: String,
    /// Le nom montré.
    pub title: String,
    /// Ce qu'il fait.
    pub description: String,
    /// Son rayon.
    pub category: Category,
    /// Sa version, celle de son manifeste.
    pub version: String,
    /// La version de Svarog qu'il demande au moins.
    pub svarog: String,
    /// La taille de l'archive, en octets.
    pub size: u64,
    /// L'empreinte SHA-256 de l'archive, en hexadécimal minuscule.
    pub sha256: String,
    /// L'adresse de l'archive `.tar.gz`.
    pub url: String,
    /// Ce qu'il apporte, les mots de `provides` du manifeste.
    pub provides: Vec<String>,
}

/// L'index entier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    /// La forme de l'index.
    pub format: u32,
    /// Les paquets, par nom.
    pub packages: Vec<Package>,
}

impl Index {
    /// L'index que portent `bytes`, chaque entrée jugée.
    ///
    /// # Errors
    ///
    /// [`PackageError::Index`] pour un JSON illisible, une forme inconnue
    /// ou une entrée refusée.
    pub fn parse(bytes: &[u8]) -> Result<Self, PackageError> {
        let index: Self = serde_json::from_slice(bytes)
            .map_err(|error| PackageError::Index(error.to_string()))?;
        if index.format != FORMAT {
            return Err(PackageError::Index(format!(
                "forme {} inconnue, ce Svarog lit la forme {FORMAT}",
                index.format
            )));
        }
        index.packages.iter().try_for_each(judge)?;
        Ok(index)
    }

    /// Le paquet `name`.
    ///
    /// # Errors
    ///
    /// [`PackageError::Unknown`] s'il n'y est pas.
    pub fn find(&self, name: &str) -> Result<&Package, PackageError> {
        self.packages
            .iter()
            .find(|package| package.name == name)
            .ok_or_else(|| PackageError::Unknown(name.to_owned()))
    }
}

/// Le refus de `package`, s'il en mérite un.
fn judge(package: &Package) -> Result<(), PackageError> {
    let refused = |why: &str| PackageError::Index(format!("« {} » : {why}", package.name));
    let named = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if package.name.is_empty() || package.name.len() > 40 || !package.name.chars().all(named) {
        return Err(refused("nom refusé"));
    }
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    if package.sha256.len() != 64 || !package.sha256.chars().all(hex) {
        return Err(refused("empreinte SHA-256 illisible"));
    }
    if numbers(&package.version).is_none() || numbers(&package.svarog).is_none() {
        return Err(refused("version illisible"));
    }
    allowed(&package.url).map_err(|_| refused("adresse hors https"))?;
    Ok(())
}
