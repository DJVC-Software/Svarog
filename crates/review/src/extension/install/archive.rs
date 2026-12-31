//! L'extraction d'une archive `.zip` ou `.tar.gz`, entrée par entrée.
//!
//! **Rien ne sort du dossier** : chaque chemin se juge avant d'écrire
//! (`budget::inside`), et un lien, symbolique ou dur, est refusé. Les
//! bibliothèques savent extraire d'un coup ; elles ne refusent pas tout ce
//! qu'on refuse ici, et elles le feraient en silence.
//!
//! **La taille se compte sur ce qui est écrit** (`Budget::write`).

use std::fs::{self, File};
use std::path::Path;

use flate2::read::GzDecoder;
use tar::EntryType;

use super::budget::{Budget, inside};
use super::error::InstallError;

/// Extrait l'archive `path` dans `dest`, dans le budget.
pub(crate) fn unpack(
    path: &Path,
    zipped: bool,
    dest: &Path,
    budget: &mut Budget,
) -> Result<(), InstallError> {
    let file = File::open(path).map_err(InstallError::io(path))?;
    if zipped {
        unzip(file, dest, budget)
    } else {
        untar(file, dest, budget)
    }
}

fn unreadable(error: impl std::fmt::Display) -> InstallError {
    InstallError::Archive(error.to_string())
}

fn unzip(file: File, dest: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    let mut archive = zip::ZipArchive::new(file).map_err(unreadable)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(unreadable)?;
        let name = entry.name().map_err(unreadable)?.into_owned();
        let target = dest.join(inside(&name)?);
        if entry.is_symlink() {
            return Err(InstallError::Link(name));
        }
        if entry.is_dir() {
            budget.enter()?;
            fs::create_dir_all(&target).map_err(InstallError::io(&target))?;
        } else {
            budget.write(&mut entry, &target)?;
            keep_mode(&target, entry.unix_mode())?;
        }
    }
    Ok(())
}

fn untar(file: File, dest: &Path, budget: &mut Budget) -> Result<(), InstallError> {
    let mut archive = tar::Archive::new(GzDecoder::new(file));
    for entry in archive.entries().map_err(unreadable)? {
        let mut entry = entry.map_err(unreadable)?;
        let name = entry.path().map_err(unreadable)?.display().to_string();
        let target = dest.join(inside(&name)?);
        let mode = entry.header().mode().ok();
        match entry.header().entry_type() {
            EntryType::Directory => {
                budget.enter()?;
                fs::create_dir_all(&target).map_err(InstallError::io(&target))?;
            }
            EntryType::Regular | EntryType::Continuous => {
                budget.write(&mut entry, &target)?;
                keep_mode(&target, mode)?;
            }
            // Les en-têtes étendus se lisent par `tar` lui-même ; un lien,
            // un périphérique ou une file ne sont pas des fichiers
            // d'extension.
            _ => return Err(InstallError::Link(name)),
        }
    }
    Ok(())
}

/// Garde le droit d'exécution d'un fichier qui l'avait : un binaire Rust
/// livré en archive doit pouvoir se lancer.
#[cfg(unix)]
fn keep_mode(path: &Path, mode: Option<u32>) -> Result<(), InstallError> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = mode.filter(|mode| mode & 0o111 != 0) {
        let permissions = fs::Permissions::from_mode(mode & 0o755);
        fs::set_permissions(path, permissions).map_err(InstallError::io(path))?;
    }
    Ok(())
}

#[cfg(not(unix))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "la même signature que sous unix, où le droit s'écrit"
)]
fn keep_mode(_path: &Path, _mode: Option<u32>) -> Result<(), InstallError> {
    Ok(())
}
