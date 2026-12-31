//! L'ouverture en deux temps (SV-493) : lire hors du service, installer
//! sous lui.
//!
//! [`ProjectService::open`] prend le verrou, lit et installe d'un seul
//! appel, et l'appelant qui tient le service derrière un `Mutex` le tient
//! donc pendant toute la lecture. Le 25/12, une lecture restée sans fin a
//! tenu ce `Mutex`, et chaque appel suivant du serveur MCP l'a attendu sur
//! un fil de l'exécuteur, jusqu'à ce qu'il n'en reste aucun pour répondre.
//!
//! Les deux temps rendent la lecture à l'appelant : il vérifie qu'aucun
//! projet n'est ouvert et obtient les bornes ([`ProjectService::opening`]),
//! prend le verrou et lit le fichier sans tenir le service
//! ([`ProjectLock::acquire`], [`load`]), puis installe ce qu'il a lu
//! ([`ProjectService::install`]). C'est lui qui décide alors combien de
//! temps il attend la lecture, et ce qu'il fait du verrou s'il cesse
//! d'attendre.
//!
//! [`load`]: crate::load

use std::path::Path;
use std::sync::Arc;

use svarog_timeline::Editor;

use crate::error::Error;
use crate::io::{Autosave, LoadReport, ProjectLock};
use crate::port::PathGuard;

use super::{OpenProject, OpenReport, ProjectService, Session, advance};

impl ProjectService {
    /// Les bornes qu'un chargement doit respecter, si aucun projet n'est
    /// ouvert : le premier temps d'une ouverture.
    ///
    /// Le refus vient avant le verrou, comme dans [`ProjectService::open`] :
    /// un projet déjà ouvert n'a pas à poser de `.lock` sur un autre.
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyOpen`] si ce service sert déjà un projet.
    pub fn opening(&self) -> Result<Arc<dyn PathGuard>, Error> {
        self.refuse_if_open()?;
        Ok(Arc::clone(&self.bounds))
    }

    /// Installe le projet que `report` a lu en `path`, sous le verrou
    /// `lock` : son index de médias, un historique vide, la révision
    /// avancée. Le second temps d'une ouverture.
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyOpen`] si un projet a été ouvert entre les deux
    /// temps ; `lock` est alors rendu, et `report` oublié.
    pub fn install(
        &mut self,
        path: &Path,
        lock: ProjectLock,
        report: LoadReport,
    ) -> Result<OpenReport, Error> {
        self.refuse_if_open()?;
        let project = report.project;
        self.media.set_index(project.media);
        self.open = Some(Session {
            project: OpenProject {
                path: path.to_path_buf(),
                editor: Editor::new(project.timeline, self.history),
                metadata: project.metadata,
                glossary: project.glossary,
                subtitles: project.subtitles,
                settings: project.settings,
            },
            autosave: Autosave::new(self.autosave_interval, path),
            lock,
        });
        advance(&mut self.revision);
        Ok(OpenReport {
            violations: report.violations,
            autosave_available: report.autosave_available,
            missing: report.missing,
        })
    }
}
