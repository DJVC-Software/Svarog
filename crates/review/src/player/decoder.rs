//! Un `ffmpeg` qui décode un fichier de la lecture sur sa sortie, tué
//! quand il tombe : un fil qui s'arrête n'en laisse aucun derrière lui.
//!
//! **Tué avec ce qu'il a lancé, attendu jusqu'au dernier** (SV-524). Le
//! `ffmpeg` du `PATH` peut n'être qu'un lanceur, celui de Chocolatey sous
//! Windows : tué seul, il laissait le vrai ffmpeg lire son morceau, qui
//! ne s'effaçait plus (erreur 32). Le décodeur naît donc dans un arbre
//! ([`Tree`]) arrêté d'un bloc, dont l'arrêt lit la sortie jusqu'à sa fin.
//!
//! **Puis le morceau lui-même le dit** (SV-528) : un processus ferme son
//! tube et ses fichiers l'un après l'autre en mourant, et la fin du tube
//! peut précéder de peu celle du morceau. L'arrêt attend donc que le
//! morceau ne soit plus tenu ([`wait_released`]) : sous Windows, qu'il
//! s'ouvre sans partage.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};

use svarog_platform::process::{Tree, wait_released};
use svarog_timeline::Timecode;

/// Un décodeur lancé, et le morceau qu'il lit.
pub(super) struct Decoder {
    tree: Tree,
    file: PathBuf,
}

impl Decoder {
    /// `ffmpeg` qui lit `file` depuis `skip`, et écrit sur sa sortie ce
    /// que disent `args`.
    ///
    /// L'instant se cherche avant l'entrée : ffmpeg décode depuis l'image
    /// clé et jette ce qui précède, si bien que la première trame est
    /// celle de l'instant, rapide sur un long fichier.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché de lancer `ffmpeg`.
    pub(super) fn spawn(
        ffmpeg: &Path,
        (file, skip): (&str, Timecode),
        args: &[&str],
    ) -> io::Result<Self> {
        let mut command = Command::new(ffmpeg);
        command
            .args(["-nostdin", "-v", "error", "-ss", &seconds(skip)])
            .arg("-i")
            .arg(OsStr::new(file))
            .args(args)
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut tree = Tree::spawn(command)?;
        if tree.stdout().is_none() {
            // Sans tube, il n'y a rien à lire : il ne tourne pas pour rien.
            let _ = tree.kill();
            return Err(io::Error::other("sortie du décodeur absente"));
        }
        Ok(Self {
            tree,
            file: PathBuf::from(file),
        })
    }

    /// Sa sortie, vérifiée au lancement.
    pub(super) fn out(&mut self) -> Option<&mut ChildStdout> {
        self.tree.stdout()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // Une attente en échec n'a rien à rattraper : la sortie est lue
        // jusqu'au bout quand même, et le morceau attendu ensuite.
        let _ = self.tree.kill();
        // Tenu encore à la borne, ou illisible, le morceau n'a rien de
        // plus à attendre : qui l'efface dira l'erreur.
        let _ = wait_released(&self.file);
    }
}

/// `at` en secondes, au millionième, tel que `-ss` le lit : calculé en
/// entiers, pour qu'aucun flottant n'arrondisse l'instant. Tronqué : la
/// trame qui commence en `at` n'est jamais jetée.
fn seconds(at: Timecode) -> String {
    let den = i128::from(at.den().get());
    let micros = i128::from(at.num()) * 1_000_000 / den;
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un instant rationnel s'écrit en secondes exactes au millionième.
    #[test]
    fn an_instant_is_written_in_seconds_to_the_microsecond() -> Result<(), svarog_timeline::Error> {
        assert_eq!(seconds(Timecode::new(51, 25)?), "2.040000");
        assert_eq!(seconds(Timecode::new(1001, 30000)?), "0.033366");
        assert_eq!(seconds(Timecode::ZERO), "0.000000");
        Ok(())
    }
}
