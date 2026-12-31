//! Le réglage des onglets (SV-369), dans un fichier du répertoire de
//! données, à côté des récents : lu au lancement, réécrit à chaque
//! changement. Ce qu'il porte se juge dans `svarog-review`
//! (`TabsConfig::read`) ; ici, seulement le disque.

use std::fs;
use std::io;
use std::path::PathBuf;

use svarog_review::TabsConfig;

use crate::server::Unwritable;

/// Le nom du fichier, dans le répertoire de données.
pub const FILE: &str = "onglets.json";

/// Le fichier qui garde le réglage des onglets.
pub struct TabsFile {
    file: PathBuf,
}

impl TabsFile {
    pub const fn new(file: PathBuf) -> Self {
        Self { file }
    }

    /// Le réglage écrit ; l'ordre par défaut si le fichier manque ou ne se
    /// lit pas.
    pub fn read(&self) -> TabsConfig {
        fs::read(&self.file)
            .map_or_else(|_| TabsConfig::default(), |bytes| TabsConfig::read(&bytes))
    }

    /// Réécrit le fichier, son répertoire créé s'il manque.
    ///
    /// # Errors
    ///
    /// [`Unwritable`] si le répertoire ou le fichier ne s'écrit pas.
    pub fn write(&self, config: &TabsConfig) -> Result<(), Unwritable> {
        let unwritable = |source| Unwritable {
            path: self.file.clone(),
            source,
        };
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir).map_err(unwritable)?;
        }
        let json = config.write().map_err(io::Error::from);
        fs::write(&self.file, json.map_err(unwritable)?).map_err(unwritable)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_review::{Tab, TabsConfig};

    use super::TabsFile;

    #[test]
    fn a_missing_file_gives_the_default_order() {
        let file = TabsFile::new("/nulle-part/onglets.json".into());
        assert_eq!(file.read(), TabsConfig::default());
    }

    #[test]
    fn what_is_written_reads_back_and_its_folder_is_created() -> Result<(), Box<dyn StdError>> {
        let dir =
            std::env::temp_dir().join(format!("svarog-review-onglets-{}", std::process::id()));
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = std::fs::remove_dir_all(&dir);
        let file = TabsFile::new(dir.join("svarog").join("onglets.json"));
        let config =
            TabsConfig::read(br#"{"order":["settings","editing"],"hidden":["converter"]}"#);
        file.write(&config)?;
        let read = file.read();
        assert_eq!(read, config);
        assert_eq!(
            read.shown(),
            vec![Tab::Settings, Tab::Editing, Tab::Broadcast]
        );
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
