//! Les médias générés du projet servi (SV-512) : poser et régler une
//! recette, puis adopter le fichier qu'une génération a produit — son
//! entrée, son proxy et sa vignette, comme à un import.

use svarog_timeline::{IdGen, MediaId};

use crate::domain::Error;
use crate::generated::{Generated, Recipe};
use crate::index::Produced;
use crate::journal;

use super::{ImportReport, MediaService};

impl MediaService {
    /// Pose `recipe` dans l'index, sous un identifiant neuf de `ids`.
    ///
    /// # Errors
    ///
    /// Celles de [`crate::MediaIndex::pose`].
    pub fn pose_recipe(&mut self, ids: &mut IdGen, recipe: Recipe) -> Result<MediaId, Error> {
        self.index.pose(ids, recipe)
    }

    /// Donne au média généré `id` la recette `recipe`.
    ///
    /// # Errors
    ///
    /// Celles de [`crate::MediaIndex::retune`].
    pub fn retune_recipe(&mut self, id: MediaId, recipe: Recipe) -> Result<(), Error> {
        self.index.retune(id, recipe)
    }

    /// Retire le média généré `id` et ce qu'il servait ; `None` s'il
    /// n'est pas généré. Voir [`crate::MediaIndex::withdraw`].
    pub fn withdraw_recipe(&mut self, id: MediaId) -> Option<Generated> {
        self.index.withdraw(id)
    }

    /// Repose `recipe` sous `id`. Voir [`crate::MediaIndex::repose`].
    pub fn repose_recipe(&mut self, id: MediaId, recipe: Recipe) {
        self.index.repose(id, recipe);
    }

    /// Fait de `produced` le fichier que le média généré `id` sert, et
    /// produit ce que la politique demande d'un import.
    ///
    /// # Errors
    ///
    /// [`Error::Import`] sur tout échec, avec le chemin du fichier
    /// produit : celles de [`crate::MediaIndex::adopt`], puis celles des
    /// ports et du cache.
    pub fn adopt_generated(
        &mut self,
        id: MediaId,
        produced: Produced<'_>,
    ) -> Result<ImportReport, Error> {
        let path = produced.path;
        let span = journal::operation!("adopt", path, media_id = tracing::field::Empty);
        journal::timed(&span, || {
            self.index.adopt(self.prober.as_ref(), id, produced)?;
            self.complete(id)
        })
        .map_err(|source| Error::Import {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }
}
