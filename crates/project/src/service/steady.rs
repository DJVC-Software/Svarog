//! Le cache des analyses de stabilisation du projet (SV-522).

use std::path::PathBuf;

use super::ProjectService;
use crate::error::Error;
use crate::io::sibling;

impl ProjectService {
    /// Le cache des analyses de stabilisation du projet ouvert :
    /// `<projet>.svarog.d/stabilize/`, à côté des médias générés, dont il
    /// reprend le régime. Rien n'y est créé.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn stabilize_dir(&self) -> Result<PathBuf, Error> {
        Ok(sibling::stabilize_dir(self.path()?))
    }
}
