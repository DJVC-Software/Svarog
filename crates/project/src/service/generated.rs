//! Les médias générés du projet ouvert (SV-512, ADR 0021) : poser une
//! recette, la régler, adopter le fichier qu'une génération a produit, et
//! où ces fichiers se rangent.
//!
//! **Le cache des médias générés est dans le répertoire frère du projet**
//! (ADR 0005) : `<projet>.svarog.d/generated/<clé>/`. Il voyage avec le
//! fichier, si bien qu'un projet ouvert sur un poste sans l'extension sert
//! encore le dernier fichier produit ; et il est sous la racine du projet,
//! sans quoi le projet ne se serait pas ouvert.
//!
//! Chaque écriture avance la révision et pose la sauvegarde automatique,
//! comme un import : les autres sessions relisent, la fenêtre voit le clip
//! basculer.
//!
//! **Poser et régler une recette se défont** (SV-513, SV-518) : chacun
//! pose un pas d'annexe dans l'historique de la timeline
//! (`Editor::annex`), qui garde la recette d'avant et celle d'après. Un
//! seul historique, un seul Ctrl+Z, dans l'ordre des gestes. La pose n'a
//! pas de recette d'avant : la défaire retire le média, la refaire le
//! repose sous son identifiant. Un clip qui le cite a été posé après lui,
//! et l'historique le défait donc avant ; un média qu'un clip cite encore
//! reste quand même, comme `MediaService::remove` refuse de retirer
//! un média cité.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use svarog_media::generated::Recipe;
use svarog_media::{ImportReport, Produced};
use svarog_timeline::{Editor, MediaId};

use super::edit::record;
use super::{ProjectService, advance};
use crate::error::Error;
use crate::io::sibling;

impl ProjectService {
    /// Pose `recipe` dans le projet ouvert, sous un identifiant neuf, sans
    /// fichier encore. La pose est un pas d'historique (SV-518), que
    /// [`ProjectService::restore_recipe`] défait et refait.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert ; [`Error::Media`]
    /// si le générateur d'identifiants est épuisé ; celles de la sauvegarde
    /// automatique, la recette étant posée.
    pub fn pose_recipe(&mut self, recipe: Recipe) -> Result<MediaId, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let ids = session.project.editor.ids_mut();
        let id = self
            .media
            .pose_recipe(ids, recipe)
            .map_err(|source| Error::Media { source })?;
        let posed = self.media.index().generated(id).map(|known| &known.recipe);
        let before = Tuned::note(id, None)?;
        let after = Tuned::note(id, posed)?;
        session.project.editor.annex(before, after);
        advance(&mut self.revision);
        record(session, self.media.index())?;
        Ok(id)
    }

    /// Donne au média généré `id` la recette `recipe` ; son fichier reste
    /// celui d'avant jusqu'à l'adoption du nouveau. Le réglage est un pas
    /// d'historique (SV-513) : `timeline_undo` rend la recette d'avant,
    /// que [`ProjectService::restore_recipe`] remet.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Media`] si `id` n'est pas un média
    /// généré ; celles de la sauvegarde automatique.
    pub fn retune_recipe(&mut self, id: MediaId, recipe: Recipe) -> Result<(), Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let before = self
            .media
            .index()
            .generated(id)
            .map(|known| known.recipe.clone());
        if before.as_ref() == Some(&recipe) {
            return Ok(());
        }
        let after = Tuned::note(id, Some(&recipe))?;
        self.media
            .retune_recipe(id, recipe)
            .map_err(|source| Error::Media { source })?;
        if let Some(before) = before {
            let before = Tuned::note(id, Some(&before))?;
            session.project.editor.annex(before, after);
        }
        advance(&mut self.revision);
        record(session, self.media.index())
    }

    /// Remet la recette qu'un pas d'historique garde, `note` tel que
    /// [`svarog_timeline::Editor::undone_annex`] ou
    /// [`svarog_timeline::Editor::redone_annex`] le rend, sans poser de
    /// pas : le retour ou la reprise l'a déjà déplacé. Une note sans
    /// recette retire le média que la pose avait posé ; une recette dont
    /// le média n'est plus là le repose. Rend le média remis.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Json`] pour une note qui ne se lit
    /// pas ; celles de la sauvegarde automatique.
    pub fn restore_recipe(&mut self, note: &str) -> Result<MediaId, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let tuned: Tuned = serde_json::from_str(note).map_err(|source| Error::Json { source })?;
        let id = tuned.media_id;
        match tuned.recipe {
            Some(recipe) => self.media.repose_recipe(id, recipe),
            None if !cited(&session.project.editor, id) => {
                self.media.withdraw_recipe(id);
            }
            None => {}
        }
        advance(&mut self.revision);
        record(session, self.media.index())?;
        Ok(id)
    }

    /// Fait de `produced` le fichier que le média généré `id` sert.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Media`] sur tout échec de la sonde,
    /// l'ancien fichier restant servi ; celles de la sauvegarde
    /// automatique.
    pub fn adopt_generated(
        &mut self,
        id: MediaId,
        produced: Produced<'_>,
    ) -> Result<ImportReport, Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        let adopted = self.media.adopt_generated(id, produced);
        advance(&mut self.revision);
        let report = adopted.map_err(|source| Error::Media { source })?;
        record(session, self.media.index())?;
        Ok(report)
    }

    /// Le cache des médias générés du projet ouvert :
    /// `<projet>.svarog.d/generated/`. Rien n'y est créé.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] si aucun projet n'est ouvert.
    pub fn generated_dir(&self) -> Result<PathBuf, Error> {
        Ok(sibling::generated_dir(self.path()?))
    }
}

/// Ce qu'un pas d'historique d'une recette garde, écrit en JSON : la
/// timeline ne lit pas ce qu'elle porte pour le projet.
#[derive(Serialize, Deserialize)]
struct Tuned {
    media_id: MediaId,
    /// `None` : le média n'était pas encore posé.
    recipe: Option<Recipe>,
}

impl Tuned {
    /// La note du média `id` sous la recette `recipe`, ou pas encore
    /// posé.
    fn note(id: MediaId, recipe: Option<&Recipe>) -> Result<String, Error> {
        let tuned = Self {
            media_id: id,
            recipe: recipe.cloned(),
        };
        serde_json::to_string(&tuned).map_err(|source| Error::Json { source })
    }
}

/// Vrai si un clip de la timeline d'`editor` cite le média `id`.
fn cited(editor: &Editor, id: MediaId) -> bool {
    editor
        .timeline()
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
        .any(|clip| clip.media == id)
}
