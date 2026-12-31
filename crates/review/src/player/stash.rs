//! Le dossier des tiges d'un lecteur (SV-504) : à lui seul, pour que le
//! ménage d'une fenêtre n'efface jamais ce qu'une autre décode.
//!
//! **Sous le répertoire des tiges du poste**, au nom du pid et d'un
//! hasard : deux lecteurs d'un même processus ont chacun le leur. Il se
//! crée au premier décodage — une fenêtre qui ne lit pas de tige n'écrit
//! rien — et s'efface à la fermeture du lecteur.
//!
//! **Le verrou dit que le processus vit** : le dossier tient un fichier
//! verrouillé, où son pid est écrit une fois le verrou pris. Le système
//! lâche le verrou à la mort du processus, tué compris, et un pid
//! réutilisé n'y change rien. Un dossier dont le verrou se prend et dont
//! le pid est écrit est donc celui d'un processus mort, et lui seul
//! s'efface ; un verrou vide est un dossier en train de naître.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Mutex, PoisonError};

/// Le fichier verrouillé d'un dossier.
const LOCK: &str = "verrou";

/// Le dossier des tiges d'un lecteur, et son verrou, une fois créé.
#[derive(Debug)]
pub(super) struct Stash {
    root: PathBuf,
    held: Mutex<Option<(PathBuf, File)>>,
}

impl Stash {
    /// Le dossier à venir d'un lecteur, sous `root`.
    pub(super) fn new(root: PathBuf) -> Self {
        Self {
            root,
            held: Mutex::new(None),
        }
    }

    /// Le dossier, créé et verrouillé au premier appel, les dossiers des
    /// processus morts effacés alors.
    pub(super) fn dir(&self) -> io::Result<PathBuf> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((dir, _)) = held.as_ref() {
            return Ok(dir.clone());
        }
        fs::create_dir_all(&self.root)?;
        let dir = self.root.join(name()?);
        fs::create_dir(&dir)?;
        let mut lock = File::create_new(dir.join(LOCK))?;
        lock.lock()?;
        write!(lock, "{}", process::id())?;
        sweep(&self.root, &dir);
        *held = Some((dir.clone(), lock));
        Ok(dir)
    }
}

impl Drop for Stash {
    fn drop(&mut self) {
        let held = self.held.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some((dir, lock)) = held.take() {
            drop(lock);
            // Au mieux : un reste se balaie au prochain lecteur ouvert.
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// Le nom d'un dossier : le pid, puis un hasard.
fn name() -> io::Result<String> {
    let mut random = [0_u8; 8];
    getrandom::fill(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(format!(
        "{}-{:016x}",
        process::id(),
        u64::from_le_bytes(random)
    ))
}

/// Efface sous `root` les dossiers des processus morts, sauf `own`.
fn sweep(root: &Path, own: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path != own && named(&path) && orphan(&path) {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// `path` a le nom d'un dossier de lecteur : un pid, un tiret, un hasard.
fn named(path: &Path) -> bool {
    let Some((pid, random)) = path
        .file_name()
        .and_then(|name| name.to_str()?.split_once('-'))
    else {
        return false;
    };
    pid.parse::<u32>().is_ok()
        && !random.is_empty()
        && random.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Le processus de `dir` est mort : son verrou se prend, et son pid y
/// est écrit. Le verrou se lâche avant que le dossier ne s'efface.
fn orphan(dir: &Path) -> bool {
    let Ok(mut lock) = File::options().read(true).write(true).open(dir.join(LOCK)) else {
        return false;
    };
    if lock.try_lock().is_err() {
        return false;
    }
    let mut pid = String::new();
    lock.read_to_string(&mut pid).is_ok() && pid.parse::<u32>().is_ok()
}

#[cfg(test)]
mod tests;
