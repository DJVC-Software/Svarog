//! La piste audio d'un média du projet (SV-451), dans la forme qu'on
//! demande, par le cache : extraite une fois, relue ensuite. C'est ce que
//! la transcription lit, en WAV 16 kHz mono.

use std::path::PathBuf;

use svarog_timeline::MediaId;

use crate::cache::{CacheCategory, CacheKey};
use crate::domain::{AudioSpec, Error};
use crate::journal;
use crate::service::MediaService;

impl MediaService {
    /// Le fichier de la piste audio du média `id` sous la forme `spec`,
    /// par le cache — extrait par le port s'il n'y est pas.
    ///
    /// Bloque le fil appelant le temps de l'extraction quand le cache doit
    /// l'écrire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`crate::AudioWriter::write_audio`] et du cache s'il ne s'écrit pas.
    pub fn audio(&mut self, id: MediaId, spec: AudioSpec) -> Result<PathBuf, Error> {
        let entry = self.info(id)?.clone();
        let span = journal::operation!("audio", entry.path, media_id = ?id);
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Audio { spec },
        };
        journal::timed(&span, || {
            self.cache
                .get_or_create(key, |path| self.audio.write_audio(&entry, spec, path))
        })
    }
}
