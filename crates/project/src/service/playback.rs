//! Où la lecture de la fenêtre range ses rendus (SV-366).
//!
//! **Dans le répertoire frère du projet** (ADR 0005), et non dans le cache
//! du serveur : le fichier rendu se nomme dans la réponse qui le donne à
//! lire, et un chemin hors des racines ne se nomme pas (ADR 0007). Le
//! répertoire frère est sous la racine du projet, sans quoi il ne se
//! serait pas ouvert.

use std::path::PathBuf;

use crate::error::Error;
use crate::io::sibling;

use super::ProjectService;

impl ProjectService {
    /// Le répertoire des rendus de lecture du projet ouvert :
    /// `<projet>.svarog.d/playback/`. Rien n'y est créé.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn playback_dir(&self) -> Result<PathBuf, Error> {
        Ok(sibling::playback_dir(self.path()?))
    }
}
