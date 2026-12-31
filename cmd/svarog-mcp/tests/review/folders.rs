//! Les dossiers tels que les épreuves de la fenêtre les observent : ceux
//! qu'elle demande au gestionnaire de fichiers de montrer (SV-352), et ce
//! qu'un dossier porte. Ni l'un ni l'autre n'est le harnais (`shown.rs`),
//! qui donne le gestionnaire à la fenêtre, et les réexporte aux épreuves.

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use svarog_review::Reveal;

/// Le gestionnaire de fichiers des épreuves : il note chaque dossier
/// qu'on lui demande de montrer, et n'ouvre rien sur le poste.
#[derive(Debug, Default)]
pub struct Folders(Mutex<Vec<PathBuf>>);

impl Folders {
    /// Chaque dossier demandé, dans l'ordre.
    pub fn shown(&self) -> Vec<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Reveal for Folders {
    fn reveal(&self, folder: &Path) -> io::Result<()> {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        shown.push(folder.to_path_buf());
        Ok(())
    }
}

/// Le nom de chaque entrée de `dir`, dans l'ordre.
pub fn listing(dir: &Path) -> Result<Vec<OsString>, Box<dyn StdError>> {
    let mut names = fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name()))
        .collect::<Result<Vec<_>, io::Error>>()?;
    names.sort();
    Ok(names)
}
