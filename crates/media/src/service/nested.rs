//! Les blocs imbriqués du projet servi (SV-525) : poser un contenu, puis
//! adopter le fichier que son rendu a produit — son entrée et sa
//! vignette, comme à un import.

use svarog_timeline::{FrameRate, IdGen, MediaId, Nest};

use crate::domain::Error;
use crate::index::Produced;
use crate::journal;

use super::{ImportReport, MediaService};

impl MediaService {
    /// Pose `nest` dans l'index, sous un identifiant neuf de `ids`.
    ///
    /// # Errors
    ///
    /// Celles de [`crate::MediaIndex::pose_nest`].
    pub fn pose_nest(
        &mut self,
        ids: &mut IdGen,
        nest: Nest,
        frame_rate: FrameRate,
    ) -> Result<MediaId, Error> {
        self.index.pose_nest(ids, nest, frame_rate)
    }

    /// Fait de `rendered` le fichier que le bloc `id` sert, et produit ce
    /// que la politique demande d'un import.
    ///
    /// # Errors
    ///
    /// [`Error::Import`] sur tout échec, avec le chemin du fichier rendu.
    pub fn adopt_nest(
        &mut self,
        id: MediaId,
        rendered: Produced<'_>,
    ) -> Result<ImportReport, Error> {
        let path = rendered.path;
        let span = journal::operation!("adopt_nest", path, media_id = tracing::field::Empty);
        journal::timed(&span, || {
            self.index.adopt_nest(self.prober.as_ref(), id, rendered)?;
            self.complete(id)
        })
        .map_err(|source| Error::Import {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    /// Donne au bloc `id` le contenu `nest`, et rend celui d'avant
    /// (SV-526).
    ///
    /// # Errors
    ///
    /// Celles de [`crate::MediaIndex::renest`].
    pub fn renest(&mut self, id: MediaId, nest: Nest) -> Result<Nest, Error> {
        self.index.renest(id, nest)
    }
}
