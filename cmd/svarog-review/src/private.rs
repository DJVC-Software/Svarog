//! Les fichiers des secrets du poste, dans le répertoire de données : l'ancien
//! fichier des clés d'API Buffer (SV-370), que leur migration au trousseau
//! vide (SV-495), l'adresse du site Svarog et la clé du PC
//! (SV-372) ; et, dans le cache, ce que Diffusion a vu des comptes
//! (SV-416). Lus au lancement, réécrits à chaque changement. Ce qu'ils
//! portent se juge dans `svarog-review` ; ici, seulement le disque.
//!
//! **Seul leur propriétaire les lit** : sous Unix, le fichier naît en 600,
//! écrit à côté puis renommé, pour qu'aucun instant ne le montre aux autres
//! comptes du poste, et pour qu'un ancien fichier aux droits plus larges
//! soit remplacé, pas réécrit. Sous Windows, le répertoire de données est
//! celui du profil, que les autres comptes ne lisent pas.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

use svarog_review::Stash;

use crate::server::Unwritable;

/// L'ancien fichier des clés Buffer, dans le répertoire de données : leur
/// migration au trousseau le vide (SV-495).
pub const KEYS: &str = "buffer.json";
/// Le fichier du site Svarog, dans le répertoire de données.
pub const SITE: &str = "site.json";
/// Les fournisseurs de génération (SV-471), dans le répertoire de données :
/// lesquels sont branchés, et vers qui un envoi a été confirmé. Aucune clé.
pub const PROVIDERS: &str = "fournisseurs.json";
/// Ce que Diffusion a vu (SV-416), dans le cache : aucune clé n'y entre,
/// mais les chiffres des comptes ne regardent que leur propriétaire.
pub const MEMO: &str = "diffusion.json";

/// Un fichier que seul son propriétaire lit.
#[derive(Debug)]
pub struct PrivateFile {
    file: PathBuf,
}

impl PrivateFile {
    pub const fn new(file: PathBuf) -> Self {
        Self { file }
    }

    /// Ce que le fichier porte ; rien s'il manque ou ne se lit pas, que
    /// la lecture prend pour un réglage vide.
    pub fn read(&self) -> Vec<u8> {
        fs::read(&self.file).unwrap_or_default()
    }

    /// Réécrit le fichier avec `bytes`, son répertoire créé s'il manque.
    ///
    /// # Errors
    ///
    /// [`Unwritable`] si le répertoire ou le fichier ne s'écrit pas.
    pub fn write(&self, bytes: &[u8]) -> Result<(), Unwritable> {
        let unwritable = |source| Unwritable {
            path: self.file.clone(),
            source,
        };
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(unwritable)?;
        }
        let aside = self.file.with_extension("json.nouveau");
        private(&aside)
            .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&aside, &self.file))
            .map_err(unwritable)
    }
}

impl Stash for PrivateFile {
    fn read(&self) -> Vec<u8> {
        Self::read(self)
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        Self::write(self, bytes).map_err(|unwritable| unwritable.source)
    }
}

/// Un fichier neuf, vide, que seul son propriétaire lit et écrit.
#[cfg(unix)]
fn private(path: &std::path::Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    // Un reste d'une écriture interrompue ne doit pas garder ses droits.
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// Un fichier neuf, vide, dans le profil de l'utilisateur.
#[cfg(not(unix))]
fn private(path: &std::path::Path) -> io::Result<File> {
    File::create(path)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::PrivateFile;

    #[test]
    fn a_missing_file_reads_as_nothing() {
        let file = PrivateFile::new("/nulle-part/buffer.json".into());
        assert!(file.read().is_empty());
    }

    #[test]
    fn a_written_file_reads_back_and_only_its_owner_reads_it() -> Result<(), Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-review-cles-{}", std::process::id()));
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("svarog").join("buffer.json");
        let file = PrivateFile::new(path.clone());
        let bytes = br#"{"keys":["cle-une","cle-deux"]}"#;
        file.write(bytes)?;
        file.write(bytes)?;
        assert_eq!(file.read(), bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)?.permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
