//! Le fichier que la fenêtre demande au serveur d'ouvrir.
//!
//! Aucun accès disque ici, ni existence ni résolution des liens : c'est le
//! serveur qui juge le fichier, et la fenêtre n'y touche pas.

use std::path::{Path, PathBuf};

/// Le chemin d'un fichier de projet, dans la forme que `project_open`
/// accepte.
///
/// Absolu, parce que le serveur ne juge qu'une forme absolue et refuse
/// l'autre par `path_outside_roots`, un refus qui nommerait les racines et
/// pas la vraie faute. UTF-8, parce qu'il voyage dans une chaîne JSON : un
/// chemin qui ne s'y écrit pas serait remplacé en route par un autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPath(String);

/// Pourquoi un chemin ne peut pas être demandé au serveur.
#[derive(Debug, thiserror::Error)]
pub enum PathError {
    /// Le chemin n'est pas absolu.
    #[error("chemin relatif : {}", .0.display())]
    Relative(PathBuf),
    /// Le chemin ne s'écrit pas en UTF-8.
    #[error("chemin hors UTF-8 : {}", .0.display())]
    NotUtf8(PathBuf),
}

impl ProjectPath {
    /// Le chemin, s'il est absolu et s'écrit en UTF-8.
    ///
    /// # Errors
    ///
    /// [`PathError::Relative`] ou [`PathError::NotUtf8`].
    pub fn new(path: PathBuf) -> Result<Self, PathError> {
        if !path.is_absolute() {
            return Err(PathError::Relative(path));
        }
        path.into_os_string()
            .into_string()
            .map(Self)
            .map_err(|raw| PathError::NotUtf8(raw.into()))
    }

    /// Le chemin, tel qu'il part dans les paramètres de `project_open`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Le dossier du fichier : la racine du serveur que l'accueil lance
    /// pour ce projet (SV-355). Le chemin lui-même s'il n'a pas de parent,
    /// une racine de disque.
    #[must_use]
    pub fn folder(&self) -> &Path {
        let path = Path::new(&self.0);
        path.parent().unwrap_or(path)
    }
}

/// Le chemin que `written` nomme, tel que l'Explorateur le copie : sans
/// les blancs ni les guillemets qui l'entourent ; `None` s'il n'en reste
/// rien. Rien d'autre ne se devine. L'accueil (SV-355) et le panneau
/// d'export (SV-352) lisent ainsi ce qu'on y tape.
pub(super) fn unquoted(written: &str) -> Option<&str> {
    let trimmed = written.trim();
    let bare = trimmed
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(trimmed)
        .trim();
    (!bare.is_empty()).then_some(bare)
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    #[test]
    fn a_relative_path_is_refused_before_any_server_sees_it() {
        let refused = ProjectPath::new(PathBuf::from("test.svarog"));
        assert!(
            matches!(&refused, Err(PathError::Relative(path)) if path.as_os_str() == "test.svarog"),
            "{refused:?}"
        );
    }

    #[test]
    fn an_absolute_path_leaves_as_it_was_written() -> Result<(), PathError> {
        let written = env::temp_dir().join("Vidéo de test.svarog");
        let path = ProjectPath::new(written.clone())?;
        assert_eq!(Some(path.as_str()), written.to_str());
        Ok(())
    }

    /// La mutation qu'il tue : le chemin du fichier rendu pour son
    /// dossier, une racine que le serveur refuserait de poser.
    #[test]
    fn the_folder_of_a_project_is_the_directory_that_holds_its_file() -> Result<(), PathError> {
        let folder = env::temp_dir().join("Vidéos");
        let path = ProjectPath::new(folder.join("Essai.svarog"))?;
        assert_eq!(path.folder(), folder);
        Ok(())
    }

    /// Un nom de fichier que JSON ne peut pas porter : une moitié de paire
    /// UTF-16 isolée sous Windows, un octet hors UTF-8 ailleurs.
    #[cfg(windows)]
    fn not_utf8() -> PathBuf {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        env::temp_dir().join(OsString::from_wide(&[0xD800, u16::from(b'x')]))
    }

    #[cfg(unix)]
    fn not_utf8() -> PathBuf {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        env::temp_dir().join(OsStr::from_bytes(b"\xffx"))
    }

    #[test]
    fn a_path_json_cannot_carry_is_refused() {
        let raw = not_utf8();
        let refused = ProjectPath::new(raw.clone());
        assert!(
            matches!(&refused, Err(PathError::NotUtf8(path)) if *path == raw),
            "{refused:?}"
        );
    }
}
