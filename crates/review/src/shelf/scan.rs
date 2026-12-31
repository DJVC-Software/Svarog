//! Ce qu'une catégorie de la bibliothèque range : ses fichiers, relus du
//! disque, et ceux que la recherche garde.
//!
//! **Le disque fait foi** : rien n'est indexé à part, un fichier posé dans
//! le dossier par le gestionnaire de fichiers paraît à la relecture
//! suivante, un fichier retiré disparaît. Les fichiers cachés (un point en
//! tête) et les dossiers sont tus : ni l'un ni l'autre ne s'importe.

use std::fs;
use std::path::{Path, PathBuf};

/// Les fichiers de `dir`, triés par nom sans égard à la casse ; aucun
/// pour un dossier illisible ou absent.
pub(super) fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| !name(path).starts_with('.'))
        .collect();
    files.sort_by_key(|path| name(path).to_lowercase());
    files
}

/// Le nom du fichier `path`, que la liste montre ; le chemin entier s'il
/// n'en a pas.
pub(super) fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Le nom de `path` sans son extension, comme un panneau de sons le
/// montre ; le nom entier s'il n'a que l'extension.
pub(super) fn title(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| name(path), |stem| stem.to_string_lossy().into_owned())
}

/// Vrai si le nom de `path` contient `query`, sans égard à la casse ; vrai
/// pour une recherche vide.
pub(super) fn matches(path: &Path, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || name(path).to_lowercase().contains(&query)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::fs;
    use std::path::Path;

    use super::{files, matches, name, title};

    /// La mutation qu'elle tue : un dossier ou un fichier caché listé, ou
    /// l'ordre du disque gardé, que `read_dir` ne promet pas.
    #[test]
    fn a_shelf_lists_its_visible_files_sorted_by_name() -> Result<(), Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-etagere-{}", std::process::id()));
        let _absent = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sous-dossier"))?;
        for file in ["zèbre.wav", "Applaudissements.mp3", ".cache", "basse.flac"] {
            fs::write(dir.join(file), b"")?;
        }
        let listed: Vec<String> = files(&dir).iter().map(|path| name(path)).collect();
        fs::remove_dir_all(&dir)?;
        assert_eq!(listed, ["Applaudissements.mp3", "basse.flac", "zèbre.wav"]);
        Ok(())
    }

    #[test]
    fn a_line_shows_the_name_without_its_extension() {
        let path = Path::new("/b/Musique/Nappe ambiante.wav");
        assert_eq!(title(path), "Nappe ambiante");
        assert_eq!(title(Path::new("/b/Musique/.wav")), ".wav");
    }

    #[test]
    fn a_missing_shelf_lists_nothing() {
        assert!(files(Path::new("/nonexistent/bibliotheque/Musique")).is_empty());
    }

    /// La mutation qu'elle tue : la casse comptée, « porte » ne trouvant
    /// pas « Porte qui claque ».
    #[test]
    fn the_search_keeps_names_that_contain_it_whatever_the_case() {
        let door = Path::new("/b/Bruitages/Porte qui claque.wav");
        assert!(matches(door, "porte"));
        assert!(matches(door, "  "));
        assert!(!matches(door, "pluie"));
    }
}
