//! La tige décodée (SV-469) : le son que le serveur a rendu des clips que
//! la fenêtre ne mixe pas, décodé une fois en PCM brut pour que le mix le
//! lise à l'échantillon près, comme une source.
//!
//! **Sur son fil** : le décodage d'une tige d'un long montage prend une
//! seconde ; ni la fenêtre ni le mix ne l'attendent. La tige d'avant
//! continue de sonner jusque-là.
//!
//! **Dans le dossier du lecteur** (`stash.rs`, SV-504), sous le
//! temporaire du poste, au nom du fichier que le serveur a rendu, tiré de
//! l'empreinte de son contenu : une tige déjà décodée se relit, et les
//! autres tiges finies de ce dossier s'effacent à chaque décodage neuf.
//! Rien d'autre ne s'efface : ni un `.part`, ni le dossier d'une autre
//! fenêtre. La fenêtre n'écrit rien dans le répertoire du projet.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use super::stash::Stash;

/// Où et par quoi une tige se décode : `ffmpeg`, et le dossier du
/// lecteur.
#[derive(Debug, Clone)]
pub(super) struct Stems {
    pub(super) ffmpeg: PathBuf,
    pub(super) stash: Arc<Stash>,
}

/// Le fichier de la tige `file` décodée, à venir sur la file rendue ;
/// `keep`, la tige que le mix lit encore, n'est pas effacée.
pub(super) fn load(
    stems: &Stems,
    file: &str,
    keep: Option<PathBuf>,
) -> Receiver<io::Result<PathBuf>> {
    let (sender, loaded) = mpsc::channel();
    let stems = stems.clone();
    let file = PathBuf::from(file);
    let spawned = thread::Builder::new()
        .name("lecture-tige".to_owned())
        .spawn(move || {
            // La lecture finie avant, personne n'attend plus la tige.
            let _ = sender.send(decoded(&stems, &file, keep.as_deref()));
        });
    if let Err(error) = spawned {
        let (sender, failed) = mpsc::channel();
        let _ = sender.send(Err(error));
        return failed;
    }
    loaded
}

/// La tige `file` décodée dans le dossier du lecteur, les autres tiges
/// finies effacées sauf `keep`.
fn decoded(stems: &Stems, file: &Path, keep: Option<&Path>) -> io::Result<PathBuf> {
    let dir = stems.stash.dir()?;
    let name = file.file_stem().unwrap_or_else(|| OsStr::new("tige"));
    let target = dir.join(name).with_extension("pcm");
    if !target.is_file() {
        let part = target.with_extension("part");
        let status = Command::new(&stems.ffmpeg)
            .args(["-nostdin", "-v", "error", "-y", "-i"])
            .arg(file)
            .args(["-vn", "-f", "s16le", "-ar", "48000", "-ac", "2"])
            .arg(&part)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !status.success() {
            let _ = fs::remove_file(&part);
            return Err(io::Error::other(format!("ffmpeg : {status}")));
        }
        fs::rename(&part, &target)?;
    }
    for entry in fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        let finished = path.extension().is_some_and(|ext| ext == "pcm");
        if finished && path != target && Some(path.as_path()) != keep {
            // Encore ouverte ailleurs, elle s'effacera à la prochaine.
            let _ = fs::remove_file(&path);
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests;
