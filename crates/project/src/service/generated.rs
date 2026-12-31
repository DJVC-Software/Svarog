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

use std::path::PathBuf;

use svarog_media::generated::Recipe;
use svarog_media::{ImportReport, Produced};
use svarog_timeline::MediaId;

use super::edit::record;
use super::{ProjectService, advance};
use crate::error::Error;
use crate::io::sibling;

impl ProjectService {
    /// Pose `recipe` dans le projet ouvert, sous un identifiant neuf, sans
    /// fichier encore.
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
        advance(&mut self.revision);
        record(session, self.media.index())?;
        Ok(id)
    }

    /// Donne au média généré `id` la recette `recipe` ; son fichier reste
    /// celui d'avant jusqu'à l'adoption du nouveau.
    ///
    /// # Errors
    ///
    /// [`Error::NoProject`] ; [`Error::Media`] si `id` n'est pas un média
    /// généré ; celles de la sauvegarde automatique.
    pub fn retune_recipe(&mut self, id: MediaId, recipe: Recipe) -> Result<(), Error> {
        let session = self.open.as_mut().ok_or(Error::NoProject)?;
        if self.media.index().generated(id).map(|known| &known.recipe) == Some(&recipe) {
            return Ok(());
        }
        self.media
            .retune_recipe(id, recipe)
            .map_err(|source| Error::Media { source })?;
        advance(&mut self.revision);
        record(session, self.media.index())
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
