//! Les dossiers d'une installation : une copie bornée d'un dossier du
//! poste, la mesure d'un clone, et le dossier provisoire qui s'efface
//! quoi qu'il arrive.
//!
//! **Un lien n'est pas copié** : il est refusé, son chemin dit. Le recopier
//! demanderait de juger où il mène, et selon le système ; une extension
//! n'en a pas besoin.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use super::budget::Budget;
use super::error::InstallError;

/// Le dossier de Git, qu'une copie ne reprend pas : une extension copiée
/// d'un dossier n'est pas un dépôt qu'on met à jour.
const GIT_DIR: &str = ".git";

/// Copie `from` dans `to`, dans le budget, sans son `.git`.
pub(crate) fn copy(from: &Path, to: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    fs::create_dir_all(to).map_err(InstallError::io(to))?;
    for entry in fs::read_dir(from).map_err(InstallError::io(from))? {
        let entry = entry.map_err(InstallError::io(from))?;
        let (path, name) = (entry.path(), entry.file_name());
        let kind = entry.file_type().map_err(InstallError::io(&path))?;
        if kind.is_symlink() {
            return Err(InstallError::Link(path.display().to_string()));
        }
        if kind.is_dir() {
            if name != GIT_DIR {
                budget.enter()?;
                copy(&path, &to.join(&name), budget)?;
            }
        } else {
            let mut file = File::open(&path).map_err(InstallError::io(&path))?;
            budget.write(&mut file, &to.join(&name))?;
        }
    }
    Ok(())
}

/// Compte `dir` dans le budget, sans suivre ses liens : un clone se juge
/// après coup, git ne bornant pas ce qu'il écrit.
pub(crate) fn measure(dir: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    for entry in fs::read_dir(dir).map_err(InstallError::io(dir))? {
        let entry = entry.map_err(InstallError::io(dir))?;
        let meta = fs::symlink_metadata(entry.path()).map_err(InstallError::io(entry.path()))?;
        budget.enter()?;
        if meta.is_dir() {
            measure(&entry.path(), budget)?;
        } else {
            budget.spend(meta.len())?;
        }
    }
    Ok(())
}

/// Un dossier provisoire, effacé quand il tombe.
#[derive(Debug)]
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    /// Un dossier neuf sous `root`, caché : `scan` ne liste pas un nom qui
    /// commence par un point.
    pub(crate) fn new(root: &Path, purpose: &str) -> Result<Self, InstallError> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        let dir = root.join(format!(".{purpose}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).map_err(InstallError::io(&dir))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Déjà déplacé ou déjà effacé : il n'y a plus rien à retirer, et
        // un reste caché n'est jamais listé.
        let _ = fs::remove_dir_all(&self.0);
    }
}
