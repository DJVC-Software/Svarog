//! D'où vient une extension à installer, lu de ce que l'utilisateur tape
//! ou choisit : un dossier, une archive, une adresse Git, ou un paquet du
//! catalogue (SV-529).
//!
//! **Seules `https://` et `git@` passent.** Git sait aussi lire
//! `file://`, et `ext::` lui fait lancer une commande : une adresse collée
//! d'une page ne doit pas pouvoir faire exécuter quoi que ce soit avant
//! même que l'extension soit activée. Un dossier local s'installe par son
//! chemin, jamais par une adresse.

use std::path::{Path, PathBuf};

use super::super::packages::Package;
use super::error::InstallError;

/// D'où installer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Un dossier du poste, copié.
    Folder(PathBuf),
    /// Une archive `.zip` ou `.tar.gz` du poste, extraite.
    Archive(PathBuf),
    /// Une adresse Git admise, clonée.
    Git(String),
    /// Un paquet du catalogue, téléchargé et vérifié, puis extrait comme
    /// une archive.
    Package(Package),
}

/// Les fins de nom d'une archive lue.
const ARCHIVES: [&str; 3] = [".zip", ".tar.gz", ".tgz"];

impl Source {
    /// La source que `text` nomme : une adresse Git si elle en a la forme,
    /// sinon un chemin du poste.
    ///
    /// # Errors
    ///
    /// [`InstallError::Address`] pour une adresse qui n'est ni `https://`
    /// ni `git@`, [`InstallError::Source`] pour un chemin qui n'est ni un
    /// dossier ni une archive.
    pub fn parse(text: &str) -> Result<Self, InstallError> {
        let text = text.trim();
        if text.starts_with("https://") || text.starts_with("git@") {
            return git(text).map(Self::Git);
        }
        if text.contains("://") || text.contains("::") {
            return Err(InstallError::Address(text.to_owned()));
        }
        let path = Path::new(text);
        if path.is_dir() {
            return Ok(Self::Folder(absolute(path)));
        }
        let lower = text.to_lowercase();
        let archive = ARCHIVES.iter().any(|end| lower.ends_with(end));
        if archive && path.is_file() {
            return Ok(Self::Archive(absolute(path)));
        }
        Err(InstallError::Source(path.to_path_buf()))
    }

    /// Vrai pour une archive `.zip`, faux pour un `.tar.gz`.
    pub(crate) fn zipped(path: &Path) -> bool {
        path.to_string_lossy().to_lowercase().ends_with(".zip")
    }
}

/// L'adresse `text`, si elle a un hôte, aucun blanc, aucun caractère de
/// contrôle, et ne commence pas par un tiret que git lirait en option.
fn git(text: &str) -> Result<String, InstallError> {
    let refused = || InstallError::Address(text.to_owned());
    let clean = !text.chars().any(|c| c.is_whitespace() || c.is_control());
    let host = text
        .strip_prefix("https://")
        .map(|rest| rest.split('/').next().unwrap_or_default())
        .or_else(|| {
            let rest = text.strip_prefix("git@")?;
            rest.split_once(':').map(|(host, _)| host)
        })
        .ok_or_else(refused)?;
    if !clean || host.is_empty() || host.starts_with('-') {
        return Err(refused());
    }
    Ok(text.to_owned())
}

/// `path` en absolu, pour que la provenance enregistrée se relise d'où
/// qu'on lance la mise à jour.
fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
