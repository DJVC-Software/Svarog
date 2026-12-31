//! Le fichier qu'un export écrit (SV-352), tel que le propriétaire le tape.
//!
//! **Jugé ici, avant qu'aucun appel ne parte** (docs/INGENIERIE.md § 7) :
//! un chemin absolu, puisque `render_start` ne juge que cette forme contre
//! ses racines et refuserait l'autre par `path_outside_roots`, un refus qui
//! nommerait les racines et pas la vraie faute ; un chemin qui nomme un
//! fichier, quand un séparateur final ou une racine de disque nomment un
//! dossier. Lu comme l'accueil lit le sien (`choice.rs`), sans les blancs
//! ni les guillemets dont l'Explorateur l'entoure. Tapé dans un champ, il
//! s'écrit en UTF-8 : JSON le porte tel quel.
//!
//! **Rien ne touche le disque ici.** Un chemin déjà occupé, le client le
//! regarde avant que rien ne parte, et l'export dit « fichier existant »
//! (`client/export.rs`) ; un dossier absent ou hors des racines du
//! serveur, c'est le serveur qui le voit, et ce qu'il en dit se montre tel
//! qu'il l'écrit.

use std::path::{self, Path, PathBuf};

use super::super::PathError;
use super::super::path::unquoted;

/// Le fichier qu'un export écrit : un chemin absolu qui nomme un fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output(String);

/// Pourquoi un fichier tapé ne part pas au serveur : un constat court, que
/// le panneau d'export montre tel quel.
#[derive(Debug, thiserror::Error)]
pub enum OutputError {
    /// Rien n'est tapé.
    #[error("fichier manquant")]
    Missing,
    /// Un chemin que le serveur ne jugerait pas.
    #[error("{0}")]
    Path(#[from] PathError),
    /// Un chemin qui nomme un dossier.
    #[error("pas un fichier : {0}")]
    Folder(String),
}

impl Output {
    /// Le fichier que `written` nomme.
    ///
    /// # Errors
    ///
    /// [`OutputError`] : rien de tapé, un chemin relatif, un dossier.
    pub fn typed(written: &str) -> Result<Self, OutputError> {
        let text = unquoted(written).ok_or(OutputError::Missing)?;
        let path = Path::new(text);
        if !path.is_absolute() {
            return Err(PathError::Relative(PathBuf::from(text)).into());
        }
        if text.ends_with(path::is_separator) || path.file_name().is_none() {
            return Err(OutputError::Folder(text.to_owned()));
        }
        Ok(Self(text.to_owned()))
    }

    /// Le chemin, tel qu'il part dans les paramètres de `render_start`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Le dossier du fichier : celui que `Ouvrir le dossier` montre.
    #[must_use]
    pub fn folder(&self) -> &Path {
        let path = Path::new(&self.0);
        path.parent().unwrap_or(path)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un dossier absolu sur les trois OS, qu'aucune épreuve ne crée.
    fn folder() -> PathBuf {
        env::temp_dir().join("Rendus")
    }

    /// Un chemin entouré comme l'Explorateur le copie se lit sans ses
    /// guillemets ; son dossier est celui qui le tient.
    ///
    /// Les mutations qu'il tue : les guillemets gardés, le fichier rendu
    /// pour son dossier.
    #[test]
    fn a_quoted_file_reads_bare_and_its_folder_holds_it() -> TestResult {
        let file = folder().join("Vidéo finale.mp4");
        let written = format!("  \"{}\" ", file.display());
        let output = Output::typed(&written)?;
        assert_eq!(Some(output.as_str()), file.to_str());
        assert_eq!(output.folder(), folder());
        Ok(())
    }

    /// La mutation qu'il tue : le chemin relatif laissé au serveur, qui le
    /// refuserait en nommant ses racines.
    #[test]
    fn a_relative_file_is_refused_before_any_call() {
        let refused = Output::typed("export.mp4");
        assert!(
            matches!(&refused, Err(OutputError::Path(PathError::Relative(path))) if path.as_os_str() == "export.mp4"),
            "{refused:?}"
        );
    }

    /// La mutation qu'il tue : le séparateur final jamais regardé, un
    /// dossier envoyé pour fichier.
    #[test]
    fn a_path_that_ends_with_a_separator_names_a_folder() {
        let written = format!("{}{}", folder().display(), path::MAIN_SEPARATOR);
        let refused = Output::typed(&written);
        assert!(
            matches!(&refused, Err(OutputError::Folder(text)) if *text == written),
            "{refused:?}"
        );
    }

    /// La mutation qu'il tue, dans `domain/path.rs` : un texte vide rendu
    /// pour un chemin, que l'accueil prendrait aussi pour un fichier.
    #[test]
    fn nothing_typed_is_a_missing_file() {
        assert!(matches!(Output::typed(" \"\" "), Err(OutputError::Missing)));
    }
}
