//! Les bornes d'une installation : ce qu'une extension pèse au plus une
//! fois copiée, et combien de fichiers elle compte.
//!
//! **La taille se compte sur les octets écrits**, jamais sur ce qu'un
//! en-tête d'archive annonce : une bombe de décompression annonce peu et
//! donne beaucoup. Chaque écriture lit au plus ce qui reste du budget, plus
//! un octet pour savoir qu'il est dépassé.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use super::error::InstallError;

/// Les bornes d'une installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Le plus d'octets écrits.
    pub bytes: u64,
    /// Le plus de fichiers et de dossiers.
    pub entries: usize,
}

/// 256 Mio et 20 000 entrées : assez pour une extension et ses
/// dépendances Python ou Node, assez peu pour ne pas remplir un disque.
pub const LIMITS: Limits = Limits {
    bytes: 256 * 1024 * 1024,
    entries: 20_000,
};

/// Ce qui reste des bornes, au fil d'une copie.
#[derive(Debug)]
pub(crate) struct Budget {
    limits: Limits,
    bytes: u64,
    entries: usize,
}

impl Budget {
    pub(crate) const fn new(limits: Limits) -> Self {
        Self {
            limits,
            bytes: 0,
            entries: 0,
        }
    }

    /// Compte une entrée de plus.
    pub(crate) fn enter(&mut self) -> Result<(), InstallError> {
        self.entries += 1;
        if self.entries > self.limits.entries {
            return Err(InstallError::TooLarge(format!(
                "{} fichiers",
                self.limits.entries
            )));
        }
        Ok(())
    }

    /// Compte `count` octets de plus.
    pub(crate) fn spend(&mut self, count: u64) -> Result<(), InstallError> {
        self.bytes = self.bytes.saturating_add(count);
        if self.bytes > self.limits.bytes {
            return Err(InstallError::TooLarge(mebibytes(self.limits.bytes)));
        }
        Ok(())
    }

    /// Écrit dans `dest` ce que `reader` donne, son dossier créé, au plus
    /// ce qui reste du budget.
    pub(crate) fn write(
        &mut self,
        reader: &mut impl Read,
        dest: &Path,
    ) -> Result<(), InstallError> {
        self.enter()?;
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(InstallError::io(dir))?;
        }
        let mut file = File::create(dest).map_err(InstallError::io(dest))?;
        let left = self.limits.bytes.saturating_sub(self.bytes);
        let written = io::copy(&mut reader.take(left + 1), &mut file)
            .map_err(|error| InstallError::Archive(error.to_string()))?;
        self.spend(written)
    }
}

/// `bytes` en Mio, pour la phrase.
fn mebibytes(bytes: u64) -> String {
    format!("{} Mio", bytes / (1024 * 1024))
}

/// `name`, le chemin d'une entrée, s'il reste dans son dossier : fait de
/// noms seulement, sans racine, sans `..` ; `.` est passé.
pub(crate) fn inside(name: &str) -> Result<PathBuf, InstallError> {
    let escape = || InstallError::Escape(name.to_owned());
    let mut kept = PathBuf::new();
    // Une archive écrite sous Windows sépare par `\`, que Linux lirait
    // comme un caractère d'un nom.
    for part in Path::new(&name.replace('\\', "/")).components() {
        match part {
            Component::Normal(part) => kept.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(escape());
            }
        }
    }
    if kept.as_os_str().is_empty() {
        return Err(escape());
    }
    Ok(kept)
}
