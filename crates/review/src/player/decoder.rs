//! Un `ffmpeg` qui décode un fichier de la lecture sur sa sortie, tué
//! quand il tombe : un fil qui s'arrête n'en laisse aucun derrière lui.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use svarog_timeline::Timecode;

/// Un décodeur lancé, et sa sortie.
pub(super) struct Decoder {
    child: Child,
    out: ChildStdout,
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
        let mut child = Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-ss", &seconds(skip)])
            .arg("-i")
            .arg(OsStr::new(file))
            .args(args)
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let Some(out) = child.stdout.take() else {
            // Sans tube, il n'y a rien à lire : il ne tourne pas pour rien.
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("sortie du décodeur absente"));
        };
        Ok(Self { child, out })
    }

    /// Sa sortie.
    pub(super) const fn out(&mut self) -> &mut ChildStdout {
        &mut self.out
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // Déjà sorti, il n'y a rien à tuer : l'erreur le dit, et rien
        // n'est à faire d'autre que de le relever.
        let _ = self.child.kill();
        let _ = self.child.wait();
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
