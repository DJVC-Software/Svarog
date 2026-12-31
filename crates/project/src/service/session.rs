//! Ce qui ouvre un projet et ce qui le rend : le créer, l'ouvrir, le
//! fermer.
//!
//! Le verrou se prend avant tout le reste (`io/lock.rs`) : rien n'est
//! construit tant que le fichier n'est pas réservé, et un chargement qui
//! échoue le rend en repartant. L'index des médias que le fichier portait
//! passe au service des médias, qui le sert jusqu'à la fermeture ; ce que
//! le chargement dit du fichier — ce que la timeline viole, les médias
//! introuvables, une sauvegarde automatique qu'un plantage a laissée —
//! revient à l'appelant dans un [`OpenReport`], qui décide.
//!
//! Un projet neuf n'écrit rien : son fichier naît à la première
//! sauvegarde. Ses dates, elles, naissent ici — `created_at` et
//! `modified_at` à l'instant du système, en secondes Unix (ADR 0005).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use svarog_media::MediaIndex;
use svarog_timeline::{Editor, Timeline, TimelineSettings, Violation};

use crate::domain::{ProjectMeta, ProjectSettings};
use crate::error::Error;
use crate::io::{Autosave, MissingMedia, ProjectLock, load};

use super::{OpenProject, ProjectService, Session, advance, unix_now};

/// Ce qu'un projet neuf reçoit.
#[derive(Debug, Clone)]
pub struct NewProject {
    /// Nom du projet, tel que l'utilisateur le donne.
    pub name: String,
    /// Base de temps, cadence et résolution du montage, fixées à la
    /// construction de la timeline.
    pub timeline: TimelineSettings,
    /// Les deux langues que la localisation lit avant de commencer.
    pub settings: ProjectSettings,
}

/// Ce qu'une ouverture rapporte du fichier : tout ce qu'un
/// [`LoadReport`](crate::LoadReport) en dit, le projet excepté — c'est le
/// service qui le tient désormais, et il se lit par
/// [`ProjectService::editor`] et [`ProjectService::media`].
#[derive(Debug)]
pub struct OpenReport {
    /// Tout ce que la timeline du fichier viole ; vide pour un fichier
    /// écrit par ce logiciel.
    pub violations: Vec<Violation>,
    /// Vrai si une sauvegarde automatique plus récente que le fichier
    /// l'attend à côté : ce qu'un plantage a laissé. Le projet ouvert
    /// reste celui du fichier ; la reprendre est à l'appelant, et
    /// [`Autosave::path`] la nomme.
    pub autosave_available: bool,
    /// Les médias qu'aucun répertoire candidat ne portait. L'ouverture
    /// n'en dépend pas : un montage se lit et se corrige sans ses
    /// fichiers.
    pub missing: Vec<MissingMedia>,
}

impl ProjectService {
    /// Ouvre un projet neuf, qui s'écrira en `path` : une timeline vide
    /// aux réglages donnés, aucun média, aucun glossaire, aucun
    /// sous-titre, ses deux dates à l'instant du système.
    ///
    /// Rien n'est écrit sur le disque, hors le fichier de verrou : le
    /// fichier de projet naît à la première [`ProjectService::save`].
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyOpen`] si ce service sert déjà un projet ;
    /// [`Error::Locked`] si un autre processus tient déjà `path`, et ce
    /// que [`ProjectLock::acquire`] refuse par ailleurs.
    pub fn new_project(&mut self, project: NewProject, path: &Path) -> Result<(), Error> {
        self.refuse_if_open()?;
        let lock = ProjectLock::acquire(path)?;
        let now = unix_now();
        let metadata = ProjectMeta {
            name: project.name,
            created_at: now,
            modified_at: now,
            app_version: self.app_version.clone(),
        };
        self.media.set_index(MediaIndex::default());
        self.open = Some(Session {
            project: OpenProject {
                path: path.to_path_buf(),
                editor: Editor::new(Timeline::new(project.timeline), self.history),
                metadata,
                glossary: None,
                subtitles: BTreeMap::new(),
                settings: project.settings,
            },
            autosave: Autosave::new(self.autosave_interval, path),
            lock,
        });
        advance(&mut self.revision);
        Ok(())
    }

    /// Ouvre le projet écrit en `path` : son verrou, son contenu, ses
    /// médias retrouvés dans `media_dirs` ou rapportés manquants, et un
    /// historique vide — le fichier porte la timeline, pas ce qu'on lui a
    /// fait (ADR 0005).
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyOpen`] si ce service sert déjà un projet ;
    /// [`Error::Locked`] si un autre processus tient `path` ; puis ce que
    /// [`load`] refuse — [`Error::Unreadable`], [`Error::NotAnObject`],
    /// [`Error::SchemaBeforeFirst`], [`Error::SchemaTooNew`],
    /// [`Error::Migration`], [`Error::Json`] ; et
    /// [`Error::MediaOutsideBounds`] si le fichier nomme un média que le
    /// [`PathGuard`](crate::PathGuard) du service refuse — avant toute
    /// sonde de ce chemin. Le verrou est rendu dans tous ces cas, et aucun
    /// projet n'est ouvert.
    pub fn open(&mut self, path: &Path, media_dirs: &[PathBuf]) -> Result<OpenReport, Error> {
        self.refuse_if_open()?;
        let lock = ProjectLock::acquire(path)?;
        let report = load(path, media_dirs, self.bounds.as_ref())?;
        self.install(path, lock, report)
    }

    /// Ferme le projet ouvert : le verrou est rendu, l'index des médias
    /// remis à vide, l'historique oublié, la révision avancée. Sans projet
    /// ouvert, ne fait rien, et la révision ne bouge pas.
    ///
    /// Ce qui n'a pas été sauvegardé est perdu du service, mais pas du
    /// disque : la sauvegarde automatique reste là où elle est, et la
    /// prochaine ouverture la signale. L'effacer ici perdrait justement ce
    /// qu'elle garde.
    pub fn close(&mut self) {
        self.media.set_index(MediaIndex::default());
        // Le verrou part avec la session ; l'OS le rend avec le
        // descripteur (`io/lock.rs`).
        if self.open.take().is_some() {
            advance(&mut self.revision);
        }
    }

    /// Refuse d'en ouvrir un second : le verrou, la sauvegarde automatique
    /// et l'index sont ceux d'un seul projet, et les remplacer sans un mot
    /// perdrait le travail du premier.
    pub(super) fn refuse_if_open(&self) -> Result<(), Error> {
        match &self.open {
            Some(session) => Err(Error::AlreadyOpen {
                path: session.project.path.clone(),
            }),
            None => Ok(()),
        }
    }
}
