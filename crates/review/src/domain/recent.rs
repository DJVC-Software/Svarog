//! Ce que l'accueil reçoit du binaire (SV-355, SV-415) : les projets
//! récents, tels que le binaire les a trouvés sur le disque, et les
//! dossiers du poste qui servent à proposer et à abréger.
//!
//! **Le disque est regardé par le binaire**, une fois, au lancement :
//! qu'un récent manque, quand il a été ouvert, où sont les affiches. Le
//! modèle n'en garde que le constat.

use std::path::PathBuf;

use super::ProjectPath;

/// Un projet récent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    /// Son fichier.
    pub path: ProjectPath,
    /// Sa dernière ouverture, en secondes depuis l'époque Unix, si la
    /// liste la garde : une liste d'avant SV-415 ne la gardait pas.
    pub opened: Option<u64>,
    /// Vrai si son fichier n'était pas là au lancement : un disque
    /// débranché, un projet déplacé ou supprimé.
    pub missing: bool,
}

impl From<ProjectPath> for Recent {
    fn from(path: ProjectPath) -> Self {
        Self {
            path,
            opened: None,
            missing: false,
        }
    }
}

/// Ce que l'accueil reçoit à sa naissance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// Les récents, du plus récent au plus ancien.
    pub recents: Vec<Recent>,
    /// Le dossier Vidéos de l'utilisateur : le dossier proposé d'un projet
    /// neuf, quand aucun récent n'en donne un.
    pub videos: Option<PathBuf>,
    /// Son dossier personnel, que l'accueil abrège en `~`.
    pub home: Option<PathBuf>,
    /// Le dossier des affiches des projets (`poster.rs`).
    pub posters: Option<PathBuf>,
}
