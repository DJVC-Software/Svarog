//! Ce que le cache ramasse derrière lui : les provisoires qu'un arrêt
//! brutal a laissés, les dossiers d'empreinte restés vides, et — quand
//! l'index ne se lit plus — les entrées elles-mêmes, pour repartir de zéro
//! sans fichier orphelin qui pèse sur le disque sans être compté.
//!
//! Tout se limite à ce que le cache a pu écrire lui-même : sous la racine,
//! les fichiers marqués `.tmp` (`key.rs`) et les dossiers d'empreinte, dont
//! le nom est le nom court d'une [`crate::MediaFingerprint`], hexadécimal
//! minuscule. Rien d'autre n'est touché, même sous une racine mal choisie.
//! Rien ici ne remonte d'erreur : ce qui résiste est dit, et l'opération
//! en cours — ouvrir le cache, évincer, retirer — n'en dépend pas.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::disk::discard;
use super::key::is_temporary;

/// Efface les provisoires sous `root` et dans ses dossiers d'empreinte,
/// puis les dossiers d'empreinte restés vides.
pub(super) fn temporaries(root: &Path) {
    for path in children(root) {
        if is_entry_dir(&path) {
            sweep_dir(&path);
        } else if is_temporary_file(&path) {
            discard(&path);
        }
    }
}

/// Efface tous les dossiers d'empreinte sous `root`, avec leur contenu :
/// ce qu'un index illisible ne permet plus de compter ni de servir.
pub(super) fn clear_entries(root: &Path) {
    for dir in children(root).into_iter().filter(|path| is_entry_dir(path)) {
        match fs::remove_dir_all(&dir) {
            Ok(()) => tracing::debug!(dir = %dir.display(), "dossier d'empreinte effacé"),
            Err(error) => {
                tracing::warn!(dir = %dir.display(), %error, "dossier d'empreinte non effacé");
            }
        }
    }
}

/// Efface le dossier de `path`, une entrée, s'il est resté vide.
pub(super) fn prune_parent(path: &Path) {
    if let Some(dir) = path.parent() {
        prune(dir);
    }
}

fn sweep_dir(dir: &Path) {
    for file in children(dir)
        .into_iter()
        .filter(|path| is_temporary_file(path))
    {
        tracing::debug!(path = %file.display(), "provisoire d'un arrêt brutal effacé");
        discard(&file);
    }
    prune(dir);
}

fn prune(dir: &Path) {
    match fs::remove_dir(dir) {
        Ok(()) => tracing::debug!(dir = %dir.display(), "dossier d'empreinte vide effacé"),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) => {}
        Err(error) => {
            tracing::warn!(dir = %dir.display(), %error, "dossier d'empreinte non effacé");
        }
    }
}

/// Les chemins sous `dir`, dans l'ordre du système ; rien si `dir` ne se
/// lit pas, et c'est dit.
fn children(dir: &Path) -> Vec<PathBuf> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(dir = %dir.display(), %error, "dossier non parcouru");
            return Vec::new();
        }
    };
    entries
        .filter_map(|entry| match entry {
            Ok(entry) => Some(entry.path()),
            Err(error) => {
                tracing::warn!(dir = %dir.display(), %error, "entrée du dossier non lue");
                None
            }
        })
        .collect()
}

fn file_name(path: &Path) -> Option<&str> {
    path.file_name().and_then(OsStr::to_str)
}

/// Un dossier au nom hexadécimal minuscule : ceux que le cache crée.
fn is_entry_dir(path: &Path) -> bool {
    path.is_dir()
        && file_name(path).is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
}

fn is_temporary_file(path: &Path) -> bool {
    path.is_file() && file_name(path).is_some_and(is_temporary)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Un dossier par test, dans le dossier temporaire du système : deux
    // tests ne se marchent pas dessus.
    fn temp_dir(name: &str) -> io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!(
            "svarog-media-cache-sweep-{}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn temporaries_are_swept_at_the_root_and_in_entry_dirs_and_emptied_dirs_go() -> TestResult {
        let root = temp_dir("temporaries")?;
        let kept = root.join("0aad407564b2060f");
        let emptied = root.join("ffffffffffffffff");
        fs::create_dir_all(&kept)?;
        fs::create_dir_all(&emptied)?;
        fs::write(root.join("cache.tmp.json"), b"{")?;
        fs::write(root.join("cache.json"), b"{}")?;
        fs::write(kept.join("proxy-540.tmp.mp4"), [0; 3])?;
        fs::write(kept.join("proxy-540.mp4"), [0; 3])?;
        fs::write(emptied.join("thumb.tmp.webp"), [0; 3])?;
        temporaries(&root);
        assert!(!root.join("cache.tmp.json").exists());
        assert!(root.join("cache.json").is_file());
        assert!(!kept.join("proxy-540.tmp.mp4").exists());
        assert!(kept.join("proxy-540.mp4").is_file());
        assert!(
            !emptied.exists(),
            "vidé de son provisoire, le dossier s'en va"
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn clearing_removes_entry_dirs_only_and_leaves_the_rest_of_the_root() -> TestResult {
        let root = temp_dir("clear")?;
        let entry_dir = root.join("0aad407564b2060f");
        let other_dir = root.join("Projets");
        fs::create_dir_all(&entry_dir)?;
        fs::create_dir_all(&other_dir)?;
        fs::write(entry_dir.join("proxy-540.mp4"), [0; 3])?;
        fs::write(other_dir.join("notes.txt"), b"x")?;
        fs::write(root.join("cache.json"), b"{")?;
        fs::write(root.join("0aad407564b2060f.txt"), b"x")?;
        clear_entries(&root);
        assert!(!entry_dir.exists());
        assert!(
            other_dir.join("notes.txt").is_file(),
            "un dossier au nom non hexadécimal reste"
        );
        assert!(
            root.join("cache.json").is_file(),
            "l'index est à l'appelant"
        );
        assert!(
            root.join("0aad407564b2060f.txt").is_file(),
            "un fichier n'est pas un dossier d'empreinte"
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn pruning_the_parent_of_an_entry_removes_it_only_once_empty() -> TestResult {
        let root = temp_dir("prune")?;
        let dir = root.join("0aad407564b2060f");
        fs::create_dir_all(&dir)?;
        let (proxy, thumb) = (dir.join("proxy-540.mp4"), dir.join("thumb.webp"));
        fs::write(&proxy, [0; 3])?;
        fs::write(&thumb, [0; 3])?;
        fs::remove_file(&proxy)?;
        prune_parent(&proxy);
        assert!(dir.is_dir(), "la vignette y est encore");
        fs::remove_file(&thumb)?;
        prune_parent(&thumb);
        assert!(!dir.exists());
        prune_parent(&thumb);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
