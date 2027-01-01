//! Le ménage du cache des médias générés (SV-518) : les dossiers
//! `<projet>.svarog.d/generated/<clé>/` qu'aucune recette ne cite plus.
//!
//! **Chaque valeur essayée laisse son dossier** : c'est ce qui permet à
//! une valeur remise, et à un retour dans l'historique, de reprendre le
//! fichier sans régénérer (`docs/extensions/generateurs.md`). Rien ne les
//! retirait ; un projet réglé une après-midi en gardait des centaines.
//!
//! **Seulement ce que le cache a pu écrire** : un dossier dont le nom est
//! une clé, trente-deux chiffres hexadécimaux minuscules. Un dossier de
//! génération en cours (`.<clé>.partial`), un fichier, tout autre nom
//! restent, comme le ménage du cache des médias ne touche que ses
//! dossiers d'empreinte (`svarog_media`, `cache/sweep.rs`).
//!
//! **Les pré-rendus des blocs imbriqués de même** (SV-526) : les fichiers
//! `<projet>.svarog.d/nested/<clé>.mkv` qu'aucun bloc ne sert ni ne
//! demande. Chaque geste fait dans un bloc en laisse un ; un fichier
//! partiel (`.<clé>.partial.mkv`) reste.
//!
//! **Au mieux** : un dossier qui ne s'efface pas coûte de la place, jamais
//! une ouverture ; il est dit au journal, et l'appelant continue.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::sibling;

/// Combien de caractères une clé de recette compte.
const KEY_LENGTH: usize = 32;

/// L'extension d'un pré-rendu de bloc.
const NESTED: &str = "mkv";

/// Efface, sous le cache des médias générés du projet écrit en `project`,
/// chaque dossier de clé que `cited` ne nomme pas ; rend ceux qui sont
/// partis.
#[must_use]
pub fn tidy_generated(project: &Path, cited: &BTreeSet<String>) -> Vec<PathBuf> {
    sweep(&sibling::generated_dir(project), cited, Shape::Folder)
}

/// Efface, sous le cache des pré-rendus des blocs du projet écrit en
/// `project`, chaque fichier `<clé>.mkv` dont `kept` ne nomme pas la clé ;
/// rend ceux qui sont partis.
#[must_use]
pub fn tidy_nested(project: &Path, kept: &BTreeSet<String>) -> Vec<PathBuf> {
    sweep(&sibling::nested_dir(project), kept, Shape::File(NESTED))
}

/// Ce qu'un cache range sous une clé.
#[derive(Clone, Copy)]
enum Shape {
    /// Un dossier nommé par la clé.
    Folder,
    /// Un fichier nommé par la clé, sous cette extension.
    File(&'static str),
}

impl Shape {
    /// La clé que porte l'entrée `name` en `path`, si elle a cette forme.
    fn key<'n>(self, name: &'n str, path: &Path) -> Option<&'n str> {
        let key = match self {
            Self::Folder => path.is_dir().then_some(name)?,
            Self::File(extension) => {
                let key = name.strip_suffix(extension)?.strip_suffix('.')?;
                path.is_file().then_some(key)?
            }
        };
        is_key(key).then_some(key)
    }
}

/// Efface sous `dir` chaque entrée de forme `shape` dont `kept` ne nomme
/// pas la clé.
fn sweep(dir: &Path, kept: &BTreeSet<String>, shape: Shape) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut gone = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(key) = shape.key(&name, &path) else {
            continue;
        };
        if kept.contains(key) {
            continue;
        }
        let removed = match shape {
            Shape::Folder => fs::remove_dir_all(&path),
            Shape::File(_) => fs::remove_file(&path),
        };
        match removed {
            Ok(()) => gone.push(path),
            Err(error) => tracing::warn!(entry = %path.display(), %error, "cache non effacé"),
        }
    }
    gone
}

/// Vrai si `name` a la forme d'une clé de recette.
fn is_key(name: &str) -> bool {
    name.len() == KEY_LENGTH
        && name
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error as StdError;
    use std::fs;

    use super::{tidy_generated, tidy_nested};

    const KEPT: &str = "0123456789abcdef0123456789abcdef";
    const STALE: &str = "fedcba9876543210fedcba9876543210";

    #[test]
    fn only_key_folders_that_no_recipe_cites_are_erased() -> Result<(), Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-tidy-{}", std::process::id()));
        let project = dir.join("projet.svarog");
        let cache = dir.join("projet.svarog.d").join("generated");
        let partial = format!(".{STALE}.partial");
        for name in [KEPT, STALE, partial.as_str(), "a-moi"] {
            fs::create_dir_all(cache.join(name))?;
        }
        let cited = BTreeSet::from([KEPT.to_owned()]);
        let gone = tidy_generated(&project, &cited);
        let mut left: Vec<String> = fs::read_dir(&cache)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        fs::remove_dir_all(&dir)?;
        assert_eq!(gone, [cache.join(STALE)]);
        assert_eq!(left, [partial.as_str(), KEPT, "a-moi"]);
        Ok(())
    }

    #[test]
    fn a_project_without_a_generated_cache_has_nothing_to_tidy() {
        let project = std::env::temp_dir()
            .join("svarog-tidy-absent")
            .join("p.svarog");
        assert!(tidy_generated(&project, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn only_renders_that_no_block_keeps_are_erased() -> Result<(), Box<dyn StdError>> {
        let dir = std::env::temp_dir().join(format!("svarog-tidy-nested-{}", std::process::id()));
        let project = dir.join("projet.svarog");
        let cache = dir.join("projet.svarog.d").join("nested");
        fs::create_dir_all(&cache)?;
        let names = [
            format!("{KEPT}.mkv"),
            format!("{STALE}.mkv"),
            format!(".{STALE}.partial.mkv"),
            format!("{STALE}.txt"),
        ];
        for name in &names {
            fs::write(cache.join(name), b"")?;
        }
        let kept = BTreeSet::from([KEPT.to_owned()]);
        let gone = tidy_nested(&project, &kept);
        let mut left: Vec<String> = fs::read_dir(&cache)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        fs::remove_dir_all(&dir)?;
        assert_eq!(gone, [cache.join(&names[1])]);
        let mut expected = vec![names[2].clone(), names[0].clone(), names[3].clone()];
        expected.sort();
        assert_eq!(left, expected);
        Ok(())
    }
}
