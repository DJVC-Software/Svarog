//! Les fichiers de l'analyse sur le disque (SV-438) : le lot à donner à
//! l'agent et le fichier d'étiquettes qu'il rend, dans le cache de
//! Svarog ; les niches de l'utilisateur, dans le dossier de données,
//! relues dès qu'elles changent, sans redémarrer.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Le lot écrit pour l'agent.
pub(crate) const BATCH: &str = "lot-etiquettes.md";
/// Le fichier d'étiquettes que l'agent écrit.
pub(crate) const REPLY: &str = "etiquettes.json";
/// Les niches de l'utilisateur.
pub(crate) const NICHES: &str = "niches.toml";
/// Le plus gros fichier relu : un fichier d'étiquettes de mille posts
/// tient en quelques centaines de kilo-octets.
const MAX_READ: u64 = 8 << 20;

/// Où vivent les fichiers de l'analyse.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    /// Le dossier de l'analyse dans le cache : le lot et les étiquettes,
    /// et le rapport pour l'agent.
    pub cache: PathBuf,
    /// Le dossier de données de Svarog, où l'utilisateur pose `niches.toml`.
    pub config: PathBuf,
}

impl Places {
    /// Les fichiers de l'analyse sous le cache `cache` (dans `analyse/`) et
    /// le dossier de données `data` de Svarog.
    #[must_use]
    pub fn under(cache: &Path, data: &Path) -> Self {
        Self {
            cache: cache.join("analyse"),
            config: data.to_path_buf(),
        }
    }

    /// Écrit `name` dans le dossier de l'analyse, créé s'il manque ; rend
    /// son chemin.
    ///
    /// # Errors
    ///
    /// Celle du disque.
    pub(crate) fn write(&self, name: &str, text: &str) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.cache)?;
        let path = self.cache.join(name);
        fs::write(&path, text)?;
        Ok(path)
    }

    /// Ce que `name` porte dans le dossier de l'analyse.
    ///
    /// # Errors
    ///
    /// Celle du disque, ou un fichier trop gros.
    pub(crate) fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        read_bounded(&self.cache.join(name))
    }

    /// Les niches de l'utilisateur et l'heure de leur écriture, si elle
    /// n'est pas `seen` ; rien si le fichier manque ou n'a pas changé.
    pub(crate) fn user_niches(&self, seen: Option<SystemTime>) -> Option<(SystemTime, String)> {
        let path = self.config.join(NICHES);
        let written = fs::metadata(&path).and_then(|meta| meta.modified()).ok()?;
        if seen == Some(written) {
            return None;
        }
        let bytes = read_bounded(&path).ok()?;
        Some((written, String::from_utf8_lossy(&bytes).into_owned()))
    }
}

fn read_bounded(path: &Path) -> io::Result<Vec<u8>> {
    if fs::metadata(path)?.len() > MAX_READ {
        return Err(io::Error::other("fichier trop gros"));
    }
    fs::read(path)
}
