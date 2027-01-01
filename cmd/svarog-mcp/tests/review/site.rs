//! Le répertoire d'une épreuve de la fenêtre, et le serveur qu'on y lance.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Un répertoire à soi sous la cible, vide.
fn test_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sv240-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le répertoire d'une épreuve : la racine du serveur, qui ne porte que
/// le projet, et à côté d'elle le cache et les journaux, pour que la liste
/// de la racine ne compte que ce qui s'y pose.
pub(crate) struct Site {
    pub(crate) dir: PathBuf,
    pub(crate) root: PathBuf,
}

impl Site {
    pub(crate) fn new(name: &str) -> Result<Self, Box<dyn StdError>> {
        let dir = test_dir(name)?;
        let root = dir.join("racine");
        fs::create_dir(&root)?;
        Ok(Self { dir, root })
    }

    /// Le fichier de projet, sous la racine : un radical, `test`, qui
    /// n'est pas le nom du projet qu'il porte.
    pub(crate) fn project(&self) -> PathBuf {
        self.root.join("test.svarog")
    }

    /// `svarog-mcp`, borné à la racine.
    ///
    /// Son cache est à ce site, et non dans le répertoire de la cible que
    /// les autres épreuves partagent : `DiskCache::new` réécrit son index à
    /// chaque construction, par un provisoire puis un renommage, et deux
    /// serveurs qui démarrent ensemble sur le même répertoire s'y disputent
    /// ce renommage (`tests/mcp_json.rs`). Le binaire de la fenêtre fait de
    /// même pour ne pas partager le cache de Claude
    /// (`cmd/svarog-review/src/server.rs`).
    pub(crate) fn server(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_svarog-mcp"));
        command
            .arg("--root")
            .arg(&self.root)
            .env("SVAROG_CACHE_DIR", self.dir.join("cache"));
        // Un site qui pose ses données (`capture_added.rs`, SV-510) les
        // donne à chaque serveur qu'il lance, l'auteur du montage compris :
        // une recette ne se génère qu'avec son extension (SV-513).
        let data = self.dir.join("donnees");
        if data.is_dir() {
            command.env("SVAROG_DATA_DIR", data);
        }
        command
    }
}
