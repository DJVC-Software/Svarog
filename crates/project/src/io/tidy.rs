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
//! **Au mieux** : un dossier qui ne s'efface pas coûte de la place, jamais
//! une ouverture ; il est dit au journal, et l'appelant continue.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::sibling;

/// Combien de caractères une clé de recette compte.
const KEY_LENGTH: usize = 32;

/// Efface, sous le cache des médias générés du projet écrit en `project`,
/// chaque dossier de clé que `cited` ne nomme pas ; rend ceux qui sont
/// partis.
#[must_use]
pub fn tidy_generated(project: &Path, cited: &BTreeSet<String>) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(sibling::generated_dir(project)) else {
        return Vec::new();
    };
    let mut gone = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_key(&name) || cited.contains(&name) || !path.is_dir() {
            continue;
        }
        match fs::remove_dir_all(&path) {
            Ok(()) => gone.push(path),
            Err(error) => {
                tracing::warn!(dir = %path.display(), %error, "dossier généré non effacé");
            }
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

    use super::tidy_generated;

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
}
