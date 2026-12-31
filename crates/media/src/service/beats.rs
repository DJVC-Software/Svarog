//! Le rythme d'un média du projet (SV-432), par le cache : analysé une
//! fois, relu ensuite.

use svarog_timeline::MediaId;

use crate::beats::{Beats, read_beats};
use crate::cache::{CacheCategory, CacheKey};
use crate::domain::Error;
use crate::journal;
use crate::service::MediaService;

impl MediaService {
    /// Le rythme de tout le média `id`, par le cache — analysé par le port
    /// s'il n'y est pas.
    ///
    /// Bloque le fil appelant le temps du décodage et de l'analyse quand
    /// le cache doit l'écrire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`crate::BeatWriter::write_beats`] et du cache s'il ne s'écrit pas ;
    /// celles de [`read_beats`] si le fichier du cache ne se relit pas.
    pub fn beats(&mut self, id: MediaId) -> Result<Beats, Error> {
        let entry = self.info(id)?.clone();
        let span = journal::operation!("beats", entry.path, media_id = ?id);
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Beats,
        };
        let path = journal::timed(&span, || {
            self.cache
                .get_or_create(key, |path| self.beats.write_beats(&entry, path))
        })?;
        read_beats(&path)
    }
}
