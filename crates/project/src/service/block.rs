//! Éditer le contenu d'un bloc imbriqué (SV-526, ADR 0023) : le monter en
//! timeline de travail, y jouer un geste, garder ce qu'il a fait.
//!
//! **Un geste dans un bloc est un pas de l'historique commun.** Le
//! contenu n'est pas dans la timeline du projet : il est dans la
//! médiathèque, gardé une fois. Le geste se joue donc sur une timeline de
//! travail montée du contenu, puis le contenu changé remplace l'ancien
//! sous le même identifiant, et un pas d'annexe garde l'un et l'autre
//! (`Editor::annex`, comme le réglage d'une recette, `generated.rs`) : un
//! seul Ctrl+Z, dans l'ordre des gestes, que [`ProjectService::restore_nest`]
//! remet.
//!
//! **Les identifiants neufs viennent du générateur du projet**
//! (`Nest::opened`) : un clip posé dans un bloc n'a jamais l'identifiant
//! d'un clip du montage, et la fenêtre qui choisit l'un ne touche pas
//! l'autre.
//!
//! **Le bloc garde son fichier jusqu'au rendu neuf** (`MediaIndex::renest`) :
//! la clé change, le serveur relance le pré-rendu, et le clip bascule à
//! l'adoption.

use std::num::NonZeroUsize;

use serde::{Deserialize, Serialize};
use svarog_media::MediaIndex;
use svarog_timeline::{Editor, Error as TimelineError, MediaId, Nest, NestError, Timeline};

use super::edit::record;
use super::{ProjectService, advance};
use crate::error::Error;

impl ProjectService {
    /// Le contenu du bloc `block` monté seul, aux réglages du projet : ce
    /// que `timeline_inspect` en montre, et ce que la garde d'un écart lit.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Command`] si `block` n'est pas un
    /// bloc ([`NestError::NotABlock`]).
    pub fn block_timeline(&self, block: MediaId) -> Result<Timeline, Error> {
        let session = self.open.as_ref().ok_or(Error::NoProject)?;
        let settings = session.project.editor.timeline().settings();
        let nest = nest_of(self.media.index(), block)?;
        nest.timeline(settings).map_err(command)
    }

    /// [`ProjectService::command`] sur le contenu du bloc `block` : `run`
    /// reçoit l'éditeur de sa timeline de travail, et ce qu'il y écrit
    /// devient le contenu du bloc, en un pas de l'historique du projet.
    /// Un geste qui n'a rien changé ne pose pas de pas.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Command`] si `block` n'est pas un
    /// bloc, si `run` refuse, ou si le contenu qu'il laisse ne fait pas un
    /// bloc — vide, une transition, un calque —, rien n'étant alors écrit ;
    /// [`Error::Json`] si la note du pas ne s'écrit pas ; celles de la
    /// sauvegarde automatique, le contenu étant changé.
    pub fn command_in<T>(
        &mut self,
        block: MediaId,
        run: impl FnOnce(&mut Editor) -> Result<T, TimelineError>,
    ) -> Result<T, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let before = nest_of(self.media.index(), block)?.clone();
        let project = &mut session.project.editor;
        let settings = project.timeline().settings();
        let opened = before
            .opened(settings, project.ids_mut())
            .map_err(command)?;
        let mut inner = Editor::new(opened, NonZeroUsize::MIN);
        let done = run(&mut inner);
        // Le générateur revient au projet, refus ou non : un identifiant
        // servi dans la timeline de travail ne ressert jamais.
        std::mem::swap(inner.ids_mut(), project.ids_mut());
        let done = done.map_err(command)?;
        let after = Nest::of(inner.timeline()).map_err(command)?;
        if after == before {
            return Ok(done);
        }
        let notes = (
            Renested::note(block, &before)?,
            Renested::note(block, &after)?,
        );
        self.media
            .renest(block, after)
            .map_err(|source| Error::Media { source })?;
        project.annex(notes.0, notes.1);
        advance(&mut self.revision);
        record(session, self.media.index())?;
        Ok(done)
    }

    /// Remet le contenu de bloc qu'un pas d'historique garde, `note` tel
    /// que [`Editor::undone_annex`] ou [`Editor::redone_annex`] le rend,
    /// sans poser de pas. Rend le bloc remis ; `None` si la note n'est pas
    /// celle d'un bloc — celle d'une recette, que
    /// [`ProjectService::restore_recipe`] lit.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Media`] si le bloc n'est plus dans
    /// la médiathèque ; celles de la sauvegarde automatique.
    pub fn restore_nest(&mut self, note: &str) -> Result<Option<MediaId>, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let Ok(renested) = serde_json::from_str::<Renested>(note) else {
            return Ok(None);
        };
        let id = renested.nested;
        self.media
            .renest(id, renested.nest)
            .map_err(|source| Error::Media { source })?;
        advance(&mut self.revision);
        record(session, self.media.index())?;
        Ok(Some(id))
    }
}

/// Vrai si `note`, l'état qu'un pas d'annexe garde, est celui d'un geste
/// fait dans un bloc : le retour le nomme alors du lot qui l'a écrit, et
/// non d'une recette.
#[must_use]
pub fn is_block_note(note: &str) -> bool {
    serde_json::from_str::<Renested>(note).is_ok()
}

/// Ce qu'un pas d'historique d'un bloc garde, écrit en JSON. Ses champs
/// ne sont pas ceux d'une recette (`generated.rs`), et aucun champ de
/// plus n'est admis : une note ne se lit jamais pour l'autre.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Renested {
    nested: MediaId,
    nest: Nest,
}

impl Renested {
    /// La note du bloc `id` sous le contenu `nest`.
    fn note(id: MediaId, nest: &Nest) -> Result<String, Error> {
        let renested = Self {
            nested: id,
            nest: nest.clone(),
        };
        serde_json::to_string(&renested).map_err(|source| Error::Json { source })
    }
}

/// Le contenu du bloc `block` de `index`.
fn nest_of(index: &MediaIndex, block: MediaId) -> Result<&Nest, Error> {
    let nested = index.nested(block).ok_or(Error::Command {
        source: NestError::NotABlock { media: block }.into(),
    })?;
    Ok(&nested.nest)
}

/// Le refus du domaine, enveloppé.
fn command(source: TimelineError) -> Error {
    Error::Command { source }
}
