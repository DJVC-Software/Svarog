//! Où chercher `ffmpeg` et `ffprobe` : `SVAROG_FFMPEG_DIR` puis le `PATH`,
//! à la manière de `which` mais sans processus.
//!
//! Le premier répertoire qui porte **les deux** binaires gagne. Chercher
//! chacun séparément apparierait un `ffmpeg` du répertoire configuré à un
//! `ffprobe` du `PATH`, de version différente.

use std::env;
use std::path::{Path, PathBuf};

use svarog_platform::config::Config;

use super::error::Error;

/// Répertoires et suffixes à essayer, dans l'ordre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Search {
    /// `SVAROG_FFMPEG_DIR` s'il est réglé, puis chaque entrée du `PATH`.
    pub dirs: Vec<PathBuf>,
    /// Suffixes d'exécutable : `PATHEXT` sous Windows (`.exe`, `.cmd`…),
    /// la chaîne vide ailleurs.
    pub extensions: Vec<String>,
}

impl Search {
    /// Le répertoire configuré, puis le `PATH` du processus.
    pub(super) fn from_env(config: &Config) -> Self {
        let path = env::var_os("PATH").unwrap_or_default();
        let dirs = config
            .paths
            .ffmpeg
            .iter()
            .cloned()
            .chain(env::split_paths(&path))
            .collect();
        Self {
            dirs,
            extensions: extensions(),
        }
    }

    /// Chemins de `ffmpeg` et `ffprobe`, dans cet ordre.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] avec tous les répertoires parcourus si aucun ne
    /// porte les deux.
    pub(super) fn locate(&self) -> Result<(PathBuf, PathBuf), Error> {
        self.dirs
            .iter()
            .find_map(|dir| {
                let ffmpeg = self.executable_in(dir, "ffmpeg")?;
                let ffprobe = self.executable_in(dir, "ffprobe")?;
                Some((ffmpeg, ffprobe))
            })
            .ok_or_else(|| Error::NotFound {
                searched: self.dirs.clone(),
            })
    }

    fn executable_in(&self, dir: &Path, name: &str) -> Option<PathBuf> {
        self.extensions
            .iter()
            .map(|ext| dir.join(format!("{name}{ext}")))
            .find(|candidate| is_executable(candidate))
    }
}

// `PATHEXT` dit ce que Windows accepte de lancer sans suffixe ; en minuscules
// pour que le chemin rendu s'écrive comme le fichier.
#[cfg(windows)]
fn extensions() -> Vec<String> {
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
    pathext
        .split(';')
        .filter(|ext| !ext.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

#[cfg(not(windows))]
fn extensions() -> Vec<String> {
    vec![String::new()]
}

// Sous Unix, un fichier sans bit d'exécution n'est pas un candidat : `which`
// passe outre, on fait pareil plutôt que d'échouer au lancement.
#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;

    use super::*;

    // Un dossier par test, dans le dossier temporaire du système : aucune
    // dépendance de test, et deux tests ne se marchent pas dessus.
    fn temp_dir(name: &str) -> io::Result<PathBuf> {
        let dir =
            env::temp_dir().join(format!("svarog-media-locate-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn touch(path: &Path) -> io::Result<()> {
        fs::write(path, b"")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }

    fn search(dirs: Vec<PathBuf>) -> Search {
        Search {
            dirs,
            extensions: vec![".x".to_owned()],
        }
    }

    #[test]
    fn nothing_found_lists_every_directory_searched_in_order() -> io::Result<()> {
        let empty = temp_dir("empty")?;
        let missing = PathBuf::from("/nonexistent/svarog-media");
        let result = search(vec![empty.clone(), missing.clone()]).locate();
        assert!(matches!(
            result,
            Err(Error::NotFound { searched }) if searched == [empty.clone(), missing]
        ));
        fs::remove_dir_all(empty)
    }

    #[test]
    fn a_directory_with_ffmpeg_alone_is_skipped_for_one_with_both() -> io::Result<()> {
        let half = temp_dir("half")?;
        touch(&half.join("ffmpeg.x"))?;
        let full = temp_dir("full")?;
        touch(&full.join("ffmpeg.x"))?;
        touch(&full.join("ffprobe.x"))?;
        let found = search(vec![half.clone(), full.clone()])
            .locate()
            .map_err(io::Error::other)?;
        assert_eq!(found, (full.join("ffmpeg.x"), full.join("ffprobe.x")));
        fs::remove_dir_all(half)?;
        fs::remove_dir_all(full)
    }

    #[test]
    fn the_configured_directory_comes_before_the_path() {
        let mut config = Config::default();
        config.paths.ffmpeg = Some(PathBuf::from("/opt/ffmpeg/bin"));
        let search = Search::from_env(&config);
        assert_eq!(search.dirs.first(), Some(&PathBuf::from("/opt/ffmpeg/bin")));
        assert!(
            search.dirs.len() > 1,
            "le PATH du processus de test est vide"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_file_without_execute_bit_is_not_a_candidate() -> io::Result<()> {
        let dir = temp_dir("noexec")?;
        fs::write(dir.join("ffmpeg.x"), b"")?;
        fs::write(dir.join("ffprobe.x"), b"")?;
        assert!(matches!(
            search(vec![dir.clone()]).locate(),
            Err(Error::NotFound { .. })
        ));
        fs::remove_dir_all(dir)
    }
}
