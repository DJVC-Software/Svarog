//! « Ajouter à la bibliothèque… » : les fichiers choisis copiés dans la
//! catégorie montrée.
//!
//! **Copiés, jamais déplacés** : l'original reste où il était, peut-être
//! dans le dossier d'un autre projet qui le lit.
//!
//! **Une copie ne remplace jamais un fichier** : un nom déjà pris reçoit
//! « (2) », puis « (3) »…, avant son extension. Un projet monté avec
//! l'ancien son le retrouverait sinon changé sous son nom.
//!
//! **Hors du fil de la fenêtre** : une vidéo de plusieurs gigaoctets se
//! copie en minutes. Le fil rend, à la fin, les fichiers qui n'ont pas pu
//! l'être.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use egui::Context;

use super::scan::name;

/// Copie `files` dans `dir` sur un fil, qui réveille `ctx` à la fin ; la
/// file rend les noms des fichiers restés dehors.
pub(super) fn copy(files: Vec<PathBuf>, dir: PathBuf, ctx: &Context) -> Receiver<Vec<String>> {
    let (sender, done) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let failed = files
            .iter()
            .filter(|file| fs::copy(file, free(&dir, file)).is_err())
            .map(|file| name(file))
            .collect();
        // Une fenêtre fermée pendant la copie ne lit plus la file.
        let _ = sender.send(failed);
        ctx.request_repaint();
    });
    done
}

/// Le chemin, dans `dir`, où copier `file` sans rien remplacer.
fn free(dir: &Path, file: &Path) -> PathBuf {
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned());
    let stem = stem.unwrap_or_else(|| name(file));
    let extension = file
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    let mut path = dir.join(format!("{stem}{extension}"));
    let mut rank = 2_u32;
    while path.exists() {
        path = dir.join(format!("{stem} ({rank}){extension}"));
        rank += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::fs;
    use std::time::Duration;

    use egui::Context;

    use super::copy;

    /// LE CRITÈRE : une copie ne remplace jamais un fichier du même nom ;
    /// l'original reste à sa place.
    ///
    /// La mutation qu'elle tue : `fs::copy` sur le nom pris, qui écrase.
    #[test]
    fn a_copy_never_replaces_a_file_of_the_same_name() -> Result<(), Box<dyn StdError>> {
        let root = std::env::temp_dir().join(format!("svarog-copie-{}", std::process::id()));
        let _absent = fs::remove_dir_all(&root);
        let (from, into) = (root.join("ailleurs"), root.join("Musique"));
        fs::create_dir_all(&from)?;
        fs::create_dir_all(&into)?;
        fs::write(into.join("basse.wav"), b"ancienne")?;
        fs::write(from.join("basse.wav"), b"nouvelle")?;
        let done = copy(
            vec![from.join("basse.wav")],
            into.clone(),
            &Context::default(),
        );
        let failed = done.recv_timeout(Duration::from_secs(5))?;
        let old = fs::read(into.join("basse.wav"))?;
        let new = fs::read(into.join("basse (2).wav"))?;
        let original = from.join("basse.wav").exists();
        fs::remove_dir_all(&root)?;
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(
            (old.as_slice(), new.as_slice()),
            (&b"ancienne"[..], &b"nouvelle"[..])
        );
        assert!(original, "l'original a été déplacé");
        Ok(())
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_by_its_name() -> Result<(), Box<dyn StdError>> {
        let into = std::env::temp_dir();
        let missing = into.join("svarog-absent-de-la-copie.wav");
        let done = copy(vec![missing], into, &Context::default());
        let failed = done.recv_timeout(Duration::from_secs(5))?;
        assert_eq!(failed, ["svarog-absent-de-la-copie.wav"]);
        Ok(())
    }
}
