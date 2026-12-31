//! Le dossier provisoire d'un rendu : le script de filtres que
//! `-/filter_complex` lit et, s'il y a des sous-titres incrustés, le
//! script ASS que le filtre `subtitles` ouvre.
//!
//! Les deux vivent aussi longtemps que ffmpeg, qui les relit en cours de
//! route — libass ne charge pas le script une fois pour toutes. Le
//! dossier s'efface donc quand la tâche de suivi tombe, quelle que soit
//! l'issue : sortie écrite, échec, annulation. C'est ce que le ticket
//! appelle « pas de provisoire oublié ».
//!
//! Un dossier par rendu, nommé du processus et de l'identifiant du
//! rendu : deux rendus du même moteur, et deux moteurs sur le même
//! poste, ne se marchent pas dessus. Un **aperçu** (SV-082, `frame.rs`)
//! n'a pas d'identifiant à porter, et prend son nom de l'horloge
//! ([`WorkDir::preview`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::SystemTime;

use crate::domain::{Error, RenderFile, RenderId};

use super::file_error;

/// Un dossier provisoire, effacé quand il tombe.
#[derive(Debug)]
pub(super) struct WorkDir {
    path: PathBuf,
}

impl WorkDir {
    /// Crée le dossier du rendu `id` dans le dossier temporaire du
    /// système.
    ///
    /// # Errors
    ///
    /// [`Error::File`] sous [`RenderFile::WorkDir`] s'il ne se crée pas.
    pub(super) fn new(id: RenderId) -> Result<Self, Error> {
        let path = std::env::temp_dir().join(format!("svarog-render-{}-{}", process::id(), id.0));
        fs::create_dir_all(&path)
            .map_err(|source| file_error(RenderFile::WorkDir, &path, &source))?;
        Ok(Self { path })
    }

    /// Un dossier provisoire qu'aucun identifiant de rendu ne nomme :
    /// celui d'un aperçu (`frame.rs`), qui n'est pas une tâche de la file
    /// et n'a donc pas de [`RenderId`].
    ///
    /// Le nom est tiré de l'horloge, et c'est `create_dir` — atomique —
    /// qui tranche une égalité : deux aperçus simultanés du même
    /// processus ne peuvent pas recevoir le même dossier, là où un
    /// compteur porté par le moteur laisserait deux moteurs du même
    /// processus se rencontrer.
    ///
    /// # Errors
    ///
    /// [`Error::File`] sous [`RenderFile::WorkDir`] si le dossier ne se
    /// crée pas, ou si autant de noms de suite sont déjà pris.
    pub(super) fn preview() -> Result<Self, Error> {
        let mut nonce = nanos();
        for _ in 0..ATTEMPTS {
            let path =
                std::env::temp_dir().join(format!("svarog-preview-{}-{nonce}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => nonce += 1,
                Err(source) => return Err(file_error(RenderFile::WorkDir, &path, &source)),
            }
        }
        Err(Error::File {
            file: RenderFile::WorkDir,
            kind: io::ErrorKind::AlreadyExists,
        })
    }

    /// Où il est.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

/// Noms essayés avant d'abandonner : une horloge à la granularité grossière
/// laisse deux aperçus simultanés se disputer des noms consécutifs, et il
/// n'y en a jamais tant à la fois.
const ATTEMPTS: u32 = 64;

/// Les nanosecondes écoulées depuis l'époque, ou zéro si l'horloge du
/// poste est réglée avant elle : ce n'est qu'un point de départ, et
/// `create_dir` tranche le reste.
fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        match fs::remove_dir_all(&self.path) {
            Ok(()) => tracing::debug!(dir = %self.path.display(), "dossier du rendu effacé"),
            // Effacé deux fois, ou jamais créé : rien à signaler.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(dir = %self.path.display(), %error, "dossier du rendu non effacé");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_directory_exists_while_the_guard_lives_and_is_gone_after_it() -> TestResult {
        let kept = {
            let dir = WorkDir::new(RenderId(7_001))?;
            let path = dir.path().to_path_buf();
            assert!(path.is_dir(), "{} n'est pas un dossier", path.display());
            fs::write(path.join("filters.txt"), b"[0:v:0]null[v1]")?;
            path
        };
        assert!(
            !kept.exists(),
            "{} est resté après le rendu",
            kept.display()
        );
        Ok(())
    }

    #[test]
    fn two_renders_of_the_same_process_get_two_directories() -> TestResult {
        let first = WorkDir::new(RenderId(7_002))?;
        let second = WorkDir::new(RenderId(7_003))?;
        assert_ne!(first.path(), second.path());
        Ok(())
    }

    #[test]
    fn two_previews_of_the_same_process_get_two_directories() -> TestResult {
        // Deux appels de suite, donc deux noms qu'une horloge grossière
        // pourrait donner égaux : c'est `create_dir` qui tranche.
        let first = WorkDir::preview()?;
        let second = WorkDir::preview()?;
        assert_ne!(first.path(), second.path());
        assert!(first.path().is_dir() && second.path().is_dir());
        Ok(())
    }
}
