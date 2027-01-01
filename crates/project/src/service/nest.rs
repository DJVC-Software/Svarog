//! Les blocs imbriqués du projet ouvert (SV-525, ADR 0023) : imbriquer et
//! désimbriquer, adopter le rendu d'un bloc, et où ces rendus se rangent.
//!
//! **Imbriquer écrit deux choses et ne pose qu'un pas.** Le contenu entre
//! dans la médiathèque sous un identifiant neuf, puis la commande pose le
//! bloc qui le cite : c'est elle, seule, que l'historique garde. La défaire
//! retire le bloc et rend les clips ; le contenu reste dans la
//! médiathèque, sans clip qui le cite, comme un média importé puis
//! retiré de la timeline — et la reprise le retrouve sous son identifiant.
//!
//! Chaque écriture avance la révision et pose la sauvegarde automatique.

use std::path::PathBuf;

use svarog_media::{ImportReport, Produced};
use svarog_timeline::{ClipId, Error as TimelineError, MediaId, NestError};

use super::edit::record;
use super::{ProjectService, advance};
use crate::error::Error;
use crate::io::sibling;

impl ProjectService {
    /// Fait de `clips` un bloc, un seul pas d'historique ; rend le bloc et
    /// le média qu'il cite.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Command`] pour ce que le domaine
    /// refuse de la sélection, rien n'étant écrit ; [`Error::Media`] si le
    /// générateur d'identifiants est épuisé ; celles de la sauvegarde
    /// automatique.
    pub fn nest(&mut self, clips: &[ClipId]) -> Result<(ClipId, MediaId), Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let editor = &mut session.project.editor;
        let plan = editor
            .timeline()
            .nest_plan(clips)
            .map_err(|source| Error::Command { source })?;
        let rate = editor.timeline().settings().frame_rate();
        let media = self
            .media
            .pose_nest(editor.ids_mut(), plan.nest().clone(), rate)
            .map_err(|source| Error::Media { source })?;
        advance(&mut self.revision);
        let reference = self.media.index().media_ref(media);
        let reference = reference.ok_or(Error::Command {
            source: NestError::Stale.into(),
        })?;
        let block = self.command(|editor| editor.nest(&plan, &reference))?;
        Ok((block, media))
    }

    /// Rend à leurs pistes les clips que le bloc `block` montre, un seul
    /// pas d'historique ; rend leurs identifiants.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Command`] si `block` n'est pas un
    /// bloc posé ([`TimelineError::UnknownClip`]) ou pour ce que le
    /// domaine refuse ; celles de la sauvegarde automatique.
    pub fn unnest(&mut self, block: ClipId) -> Result<Vec<ClipId>, Error> {
        let session = self.open.as_ref().ok_or(Error::NoProject)?;
        let unknown = || Error::Command {
            source: TimelineError::UnknownClip { clip: block },
        };
        let (_, clip) = session
            .project
            .editor
            .timeline()
            .clip(block)
            .ok_or_else(unknown)?;
        let nested = self.media.index().nested(clip.media).ok_or_else(unknown)?;
        let nest = nested.nest.clone();
        self.command(|editor| editor.unnest(block, &nest))
    }

    /// Fait du fichier `rendered` celui que le bloc `id` sert.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Media`] sur tout échec de la sonde,
    /// l'ancien fichier restant servi ; celles de la sauvegarde
    /// automatique.
    pub fn adopt_nest(
        &mut self,
        id: MediaId,
        rendered: Produced<'_>,
    ) -> Result<ImportReport, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let adopted = self.media.adopt_nest(id, rendered);
        advance(&mut self.revision);
        let report = adopted.map_err(|source| Error::Media { source })?;
        record(session, self.media.index())?;
        Ok(report)
    }

    /// Le cache des rendus des blocs du projet ouvert :
    /// `<projet>.svarog.d/nested/`. Rien n'y est créé.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn nested_dir(&self) -> Result<PathBuf, Error> {
        Ok(sibling::nested_dir(self.path()?))
    }
}
