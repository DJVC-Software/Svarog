//! Le dossier des conversions (SV-371), créé avant le serveur (SV-389).
//!
//! La fenêtre le donne à chaque `svarog-mcp` qu'elle lance comme racine de
//! plus, pour que l'import d'une conversion passe. Or le serveur refuse une
//! racine qui n'existe pas et meurt au démarrage : avant la première
//! conversion, chaque projet s'ouvrait sur « serveur perdu ».
//!
//! **Ajouter cette racine en retirait une autre** : sans `--root`, le
//! serveur prend son répertoire courant ; une liste qui n'est plus vide l'en
//! privait, et un projet ouvert d'un double-clic tombait hors des racines.
//! Sans racine écrite, c'est donc le dossier du projet qui est donné.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use svarog_review::ProjectPath;

/// Le dossier des conversions sous le répertoire de données `data`, créé
/// s'il manque.
pub fn made(data: &Path) -> io::Result<PathBuf> {
    let dir = data.join("conversions");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Les racines du serveur d'un projet ouvert de la ligne : celles écrites,
/// ou le dossier de `project` s'il n'y en a aucune ; puis les dossiers de
/// la fenêtre, `outside` : les conversions, puis la bibliothèque (SV-390).
pub fn roots(written: Vec<OsString>, project: &ProjectPath, outside: &[PathBuf]) -> Vec<OsString> {
    let mut roots = written;
    if roots.is_empty() {
        roots.push(project.folder().into());
    }
    roots.extend(outside.iter().map(OsString::from));
    roots
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::ffi::OsString;
    use std::path::PathBuf;

    use svarog_review::ProjectPath;

    use super::{made, roots};

    /// LE CRITÈRE : un projet ouvert sans `--root`, d'un double-clic, a son
    /// dossier pour racine avec les conversions et la bibliothèque ; des
    /// racines écrites restent seules, suivies des mêmes.
    ///
    /// La mutation qu'elle tue : les conversions seules, qui laissaient le
    /// projet hors des racines.
    #[test]
    fn a_project_opened_without_root_has_its_folder_for_root() -> Result<(), Box<dyn StdError>> {
        // Absolu sur chaque système : `/films` n'a pas de lecteur, et
        // Windows le tient pour relatif (SV-520).
        let at = |parts: &[&str]| {
            let base = PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" });
            parts.iter().fold(base, |path, part| path.join(part))
        };
        let project = ProjectPath::new(at(&["films", "essai", "montage.svarog"]))?;
        let outside = [
            at(&["donnees", "conversions"]),
            at(&["donnees", "bibliotheque"]),
        ];
        let alone = roots(Vec::new(), &project, &outside);
        assert_eq!(
            alone,
            [
                OsString::from(at(&["films", "essai"])),
                OsString::from(&outside[0]),
                OsString::from(&outside[1])
            ]
        );
        let written = roots(vec![OsString::from(at(&["disque"]))], &project, &outside);
        assert_eq!(
            written,
            [
                OsString::from(at(&["disque"])),
                OsString::from(&outside[0]),
                OsString::from(&outside[1])
            ]
        );
        Ok(())
    }

    /// LE CRITÈRE : un répertoire de données neuf, sans conversion, rend un
    /// dossier qui existe ; refait, il le rend encore, sans erreur.
    ///
    /// La mutation qu'il tue : le chemin rendu sans le dossier, que le
    /// serveur refuserait en racine.
    #[test]
    fn the_conversions_folder_exists_before_any_conversion() -> Result<(), Box<dyn StdError>> {
        let data = std::env::temp_dir().join(format!("svarog-donnees-{}", std::process::id()));
        let _ = fs_remove(&data);
        let dir = made(&data)?;
        assert!(dir.is_dir(), "{} absent", dir.display());
        assert_eq!(made(&data)?, dir);
        fs_remove(&data)?;
        Ok(())
    }

    fn fs_remove(dir: &std::path::Path) -> std::io::Result<()> {
        std::fs::remove_dir_all(dir)
    }
}
