//! Le gestionnaire de fichiers du système, que `Ouvrir le dossier` lance
//! depuis le panneau d'export (SV-352) : `explorer.exe` sous Windows, `open`
//! sous macOS, `xdg-open` ailleurs, le dossier pour seul argument, sans
//! shell (docs/INGENIERIE.md § 7).
//!
//! **Lancé, jamais attendu** : le gestionnaire vit sa vie, la fenêtre la
//! sienne. Le processus naît sur le runtime de la fenêtre, qui récolte sous
//! Unix un enfant sorti que personne n'attend. Son code de sortie ne se lit
//! pas : `explorer.exe` sort sur 1 même quand il ouvre le dossier.
//!
//! **Le dossier part avec les séparateurs du système** : `explorer.exe`,
//! qui lit lui-même sa ligne de commande, ouvre ses « Documents » au lieu
//! d'un `C:/Users/…` tapé avec des barres obliques.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use svarog_review::Reveal;
use tokio::process::Command;
use tokio::runtime::Handle;

/// Le gestionnaire de fichiers de ce système.
#[cfg(windows)]
const PROGRAM: &str = "explorer.exe";
#[cfg(target_os = "macos")]
const PROGRAM: &str = "open";
#[cfg(all(unix, not(target_os = "macos")))]
const PROGRAM: &str = "xdg-open";

/// Le gestionnaire de fichiers, lancé sur le runtime de la fenêtre.
#[derive(Debug)]
pub struct FileManager {
    runtime: Handle,
}

impl FileManager {
    /// Le gestionnaire de fichiers, dont les processus naissent sur
    /// `runtime`.
    pub const fn new(runtime: Handle) -> Self {
        Self { runtime }
    }
}

impl Reveal for FileManager {
    fn reveal(&self, folder: &Path) -> io::Result<()> {
        // Un processus tokio s'enregistre auprès du runtime qui le récolte :
        // le lancement se fait dans son contexte, depuis le fil de la
        // fenêtre.
        let _entered = self.runtime.enter();
        command(folder).spawn().map(drop)
    }
}

/// Le gestionnaire de fichiers sur `folder`, ses trois flux fermés.
fn command(folder: &Path) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .arg(folder.components().collect::<PathBuf>())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::ffi::OsStr;

    use super::*;

    /// Le programme attendu, écrit à la main par système.
    #[cfg(windows)]
    const EXPECTED: &str = "explorer.exe";
    #[cfg(target_os = "macos")]
    const EXPECTED: &str = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    const EXPECTED: &str = "xdg-open";

    /// Aucune épreuve ne lance le gestionnaire : elle lit la commande.
    ///
    /// La mutation qu'il tue : le dossier remis à un shell, `cmd /C start`.
    #[test]
    fn the_file_manager_receives_the_folder_as_its_only_argument() {
        let folder = env::temp_dir().join("Rendus");
        let command = command(&folder);
        let line = command.as_std();
        assert_eq!(line.get_program(), EXPECTED);
        let args: Vec<&OsStr> = line.get_args().collect();
        assert_eq!(args, [folder.as_os_str()]);
    }

    /// La mutation qu'il tue : le dossier passé tel que tapé.
    #[cfg(windows)]
    #[test]
    fn a_folder_typed_with_slashes_reaches_explorer_with_backslashes() {
        let command = command(Path::new("C:/Users/Rendus"));
        let args: Vec<&OsStr> = command.as_std().get_args().collect();
        assert_eq!(args, [OsStr::new(r"C:\Users\Rendus")]);
    }
}
