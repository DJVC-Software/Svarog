//! Ce que l'accueil choisit (SV-355) : un projet à ouvrir, ou un projet
//! neuf à créer sous un dossier.
//!
//! **Ce qui est tapé ou déposé est jugé ici**, avant qu'aucun serveur ne
//! soit lancé (docs/INGENIERIE.md § 7) : un chemin absolu et en UTF-8,
//! comme `project_open` le veut ([`ProjectPath`]) ; un fichier `.svarog`
//! pour l'ouvrir ; un nom qui soit un nom de fichier pour le créer. Rien
//! ici ne touche le disque : qu'un dossier existe, qu'un fichier manque ou
//! qu'il soit déjà là, c'est le binaire qui le voit, avant de lancer le
//! serveur (`cmd/svarog-review`), et la création qui revoit le fichier
//! d'un projet neuf sous son verrou (`client/create.rs`).
//!
//! **Un chemin tapé se lit comme l'Explorateur le copie** : entre
//! guillemets, entouré de blancs. Les deux s'ôtent ; rien d'autre ne se
//! devine.
//!
//! **Le fichier d'un projet neuf porte son nom** : `<dossier>/<nom>.svarog`.
//! Un nom qui ne serait pas un nom de fichier est refusé plutôt que
//! changé : un séparateur sortirait du dossier ; sous Windows, `:`
//! nommerait un flux de données d'un autre fichier, et un point final
//! serait ôté par le système, le projet ne s'appelant plus comme son
//! fichier.

use std::path::{Path, PathBuf};

use super::path::unquoted;
use super::{Cadence, Draft, Format, PathError, ProjectPath};

/// L'extension d'un fichier de projet.
const EXTENSION: &str = "svarog";

/// Ce qu'aucun nom de fichier ne porte sous Windows, `/` compris ; les
/// caractères de contrôle aussi, jugés à part.
const FORBIDDEN: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Le projet que l'accueil fait lancer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Le projet de ce fichier, à ouvrir.
    Open(ProjectPath),
    /// Un projet neuf, à créer.
    Create {
        /// Le fichier où il s'écrira.
        path: ProjectPath,
        /// Ce que `project_new` en reçoit.
        draft: Draft,
    },
}

/// Pourquoi l'accueil ne fait rien lancer : un constat court, que
/// l'accueil montre tel quel.
#[derive(Debug, thiserror::Error)]
pub enum ChoiceError {
    /// Aucun nom pour le projet neuf.
    #[error("nom manquant")]
    NameMissing,
    /// Un nom qui n'est pas un nom de fichier.
    #[error("nom invalide : {0}")]
    NameInvalid(String),
    /// Aucun dossier pour le projet neuf.
    #[error("dossier manquant")]
    FolderMissing,
    /// Aucun fichier à ouvrir.
    #[error("fichier manquant")]
    FileMissing,
    /// Un chemin que le serveur ne recevrait pas.
    #[error("{0}")]
    Path(#[from] PathError),
    /// Un fichier qui n'est pas un projet.
    #[error("pas un fichier .svarog : {}", .0.display())]
    NotProject(PathBuf),
}

impl Choice {
    /// Le projet neuf `name`, sous le dossier que `folder` nomme, à ce
    /// cadre et à cette cadence.
    ///
    /// # Errors
    ///
    /// [`ChoiceError`] : un nom ou un dossier manquant, un nom qui n'est
    /// pas un nom de fichier, un dossier relatif.
    pub fn create(
        name: &str,
        folder: &str,
        format: Format,
        cadence: Cadence,
    ) -> Result<Self, ChoiceError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ChoiceError::NameMissing);
        }
        let forbidden = |c: char| c.is_control() || FORBIDDEN.contains(&c);
        if name.ends_with('.') || name.chars().any(forbidden) {
            return Err(ChoiceError::NameInvalid(name.to_owned()));
        }
        let folder = typed(folder).ok_or(ChoiceError::FolderMissing)?;
        if !folder.is_absolute() {
            return Err(PathError::Relative(folder).into());
        }
        let path = ProjectPath::new(folder.join(format!("{name}.{EXTENSION}")))?;
        let draft = Draft {
            name: name.to_owned(),
            format,
            cadence,
        };
        Ok(Self::Create { path, draft })
    }

    /// Le projet du fichier que `written` nomme.
    ///
    /// # Errors
    ///
    /// [`ChoiceError`] : rien d'écrit, ou ce que [`Choice::project`] refuse.
    pub fn open(written: &str) -> Result<Self, ChoiceError> {
        let path = typed(written).ok_or(ChoiceError::FileMissing)?;
        Self::project(&path)
    }

    /// Le projet du fichier `path`, déposé sur la fenêtre ou relu de la
    /// liste des récents.
    ///
    /// # Errors
    ///
    /// [`ChoiceError::NotProject`] hors de l'extension `.svarog`, quelle
    /// qu'en soit la casse ; ce que [`ProjectPath::new`] refuse.
    pub fn project(path: &Path) -> Result<Self, ChoiceError> {
        let svarog = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
        if !svarog {
            return Err(ChoiceError::NotProject(path.to_path_buf()));
        }
        Ok(Self::Open(ProjectPath::new(path.to_path_buf())?))
    }

    /// Le fichier du projet choisi.
    #[must_use]
    pub const fn path(&self) -> &ProjectPath {
        match self {
            Self::Open(path) | Self::Create { path, .. } => path,
        }
    }
}

/// Le chemin que `written` nomme, sans les blancs ni les guillemets qui
/// l'entourent ; `None` s'il n'en reste rien.
fn typed(written: &str) -> Option<PathBuf> {
    unquoted(written).map(PathBuf::from)
}

#[cfg(test)]
mod tests;
