//! La sauvegarde explicite : ce que le fichier dit de sa dernière
//! écriture, le fichier, la sauvegarde automatique rendue caduque.
//!
//! `save` (SV-112) écrit le projet tel qu'il le reçoit — il ne connaît ni
//! horloge, ni version de logiciel, ni sauvegarde automatique. C'est donc
//! ici que `modified_at` prend l'instant du système et `app_version` la
//! version que le service annonce, juste avant l'écriture : les deux
//! champs disent *qui a écrit le fichier en dernier, et quand*, et ils
//! mentiraient si seule la création les posait — un projet créé par une
//! version et sauvegardé par une autre annoncerait la première.
//!
//! C'est ici enfin que [`Autosave::clear`](crate::Autosave::clear) efface
//! ce qui n'était pas dans le fichier et qui y est maintenant. L'ordre
//! compte : la sauvegarde automatique ne s'efface qu'une fois le fichier
//! écrit pour de bon, une écriture refusée laissant le travail là où il
//! était.

use crate::error::Error;
use crate::io::save;

use super::{ProjectService, unix_now};

impl ProjectService {
    /// Écrit le projet ouvert dans son fichier — provisoire synchronisé,
    /// renommage atomique, version précédente gardée en `.bak` (SV-112) —
    /// après avoir remis `modified_at` à l'instant du système et
    /// `app_version` à celle du service, puis efface la sauvegarde
    /// automatique.
    ///
    /// `created_at` ne bouge pas : un projet n'est créé qu'une fois.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ;
    /// [`Error::Json`] et [`Error::Unwritable`] si le fichier ne s'écrit
    /// pas, son contenu précédent intact ; [`Error::Unremovable`] si la
    /// sauvegarde automatique résiste à l'effacement, le fichier étant
    /// alors écrit. Les deux champs portent la tentative dans tous les
    /// cas : c'est le projet en mémoire qui a été marqué, et la sauvegarde
    /// suivante le remarquera.
    pub fn save(&mut self) -> Result<(), Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        session.project.metadata.modified_at = unix_now();
        session
            .project
            .metadata
            .app_version
            .clone_from(&self.app_version);
        save(
            session.project.parts(self.media.index()),
            &session.project.path,
        )?;
        session.autosave.clear()
    }
}
