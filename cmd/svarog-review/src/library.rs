//! La bibliothèque de sons et de médias (SV-390), créée au lancement avec
//! ses catégories, comme le dossier des conversions (`conversions.rs`).
//!
//! **Racine de plus de chaque serveur que la fenêtre lance** : un fichier
//! de la bibliothèque s'importe par `media_import`, que le serveur refuse
//! hors de ses racines. Créée avant lui, parce qu'il meurt au démarrage sur
//! une racine absente (SV-389) ; ses catégories avec elle, pour que le
//! panneau ouvre sur des dossiers qui existent et où l'on peut déposer.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use svarog_review::Shelf;

/// La bibliothèque sous le répertoire de données `data`, et un dossier par
/// catégorie, créés s'ils manquent.
pub fn made(data: &Path) -> io::Result<PathBuf> {
    let root = data.join("bibliotheque");
    for shelf in Shelf::ALL {
        fs::create_dir_all(root.join(shelf.folder()))?;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::fs;

    use super::made;

    /// LE CRITÈRE : un répertoire de données neuf rend une bibliothèque
    /// dont les quatre catégories existent ; refait, il la rend encore,
    /// sans erreur ni perte de ce qu'elle porte.
    ///
    /// La mutation qu'il tue : la racine seule créée, le panneau ouvrant
    /// sur des catégories absentes où rien ne se copie.
    #[test]
    fn the_library_and_its_categories_exist_on_a_fresh_data_dir() -> Result<(), Box<dyn StdError>> {
        let data = std::env::temp_dir().join(format!("svarog-bibliotheque-{}", std::process::id()));
        // Absent au premier passage : rien à retirer n'est pas un échec.
        let _ = fs::remove_dir_all(&data);
        let root = made(&data)?;
        fs::write(root.join("Musique").join("basse.wav"), b"")?;
        let again = made(&data)?;
        let present =
            ["Musique", "Bruitages", "Voix", "Images"].map(|name| root.join(name).is_dir());
        let kept = root.join("Musique").join("basse.wav").is_file();
        fs::remove_dir_all(&data)?;
        assert_eq!(again, root);
        assert_eq!(present, [true; 4]);
        assert!(kept, "la bibliothèque a perdu un fichier");
        Ok(())
    }
}
