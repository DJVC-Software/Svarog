//! Un dossier d'épreuve, neuf, effacé quand il tombe ; et les manifestes
//! qu'on y pose. Jamais le vrai dossier d'extensions de l'utilisateur.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::extension::MANIFEST;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Un dossier neuf, propre à l'épreuve `name`.
pub(crate) struct Dir(pub(crate) PathBuf);

impl Dir {
    pub(crate) fn new(name: &str) -> Result<Self, Box<dyn StdError>> {
        let count = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "svarog-sv511-{name}-{}-{count}",
            std::process::id()
        ));
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    pub(crate) fn join(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.join(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        // Un reste dans le temporaire ne fausse aucune autre épreuve : chaque
        // dossier a son nom.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Le manifeste de l'extension `name`, en version `version`.
pub(crate) fn manifest(name: &str, version: &str) -> String {
    format!(
        "name = \"{name}\"\ntitle = \"Essai {name}\"\nversion = \"{version}\"\n\
         description = \"Une extension d'épreuve.\"\ncommand = [\"python3\", \"main.py\"]\n"
    )
}

/// Une extension `name` dans `dir`, son manifeste et un `main.py`.
pub(crate) fn write(dir: &Path, name: &str, version: &str) -> Result<(), Box<dyn StdError>> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(MANIFEST), manifest(name, version))?;
    fs::write(dir.join("main.py"), "print('bonjour')\n")?;
    Ok(())
}

/// Les noms des dossiers visibles de `root`.
pub(crate) fn listed(root: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut names: Vec<String> = fs::read_dir(root)?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}
