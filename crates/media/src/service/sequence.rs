//! Importer une suite d'images comme une vidéo (SV-433), sans l'encoder
//! d'abord : la compter, la sonder à sa cadence, l'identifier, puis lui
//! donner proxy et vignette comme à un fichier (`service.rs`).
//!
//! La cadence arrive de l'appelant : rien dans des PNG ne la dit, et
//! ffmpeg, à qui on ne la donne pas, lit 25 i/s. Une fois l'entrée
//! écrite, elle est dans sa description ([`crate::ImageSequence`]) et
//! chaque lecteur la reprend de là.

use std::path::Path;

use svarog_timeline::{FrameRate, IdGen};

use crate::domain::Error;
use crate::journal;

use super::{ImportReport, MediaService};

impl MediaService {
    /// Importe la suite d'images que `path` désigne — son motif,
    /// `…/frames/%05d.png`, ou son dossier —, lue à `rate` : chaque image
    /// est une trame, la durée est leur nombre à cette cadence. Le reste
    /// est celui de [`MediaService::import`] : même identifiant pour un
    /// contenu déjà connu, proxy et vignette par le cache.
    ///
    /// Le chemin de l'entrée est le motif, même quand on a donné le
    /// dossier.
    ///
    /// # Errors
    ///
    /// [`Error::Import`] sur tout échec, avec `path` et la cause :
    /// [`Error::SequenceGap`] avec le numéro de la première image qui
    /// manque ; [`Error::Unsupported`] pour un dossier sans images
    /// numérotées ou qui en porte plusieurs familles ; [`Error::NotFound`]
    /// si rien ne porte le motif ; puis celles de [`MediaService::import`].
    pub fn import_sequence(
        &mut self,
        ids: &mut IdGen,
        path: &Path,
        rate: FrameRate,
    ) -> Result<ImportReport, Error> {
        let span = journal::operation!("import", path, media_id = tracing::field::Empty);
        journal::timed(&span, || {
            let id = self
                .index
                .import_sequence(self.prober.as_ref(), ids, (path, rate))?;
            self.complete(id)
        })
        .map_err(|source| Error::Import {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }
}
