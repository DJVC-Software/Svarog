//! La sonie d'un média du projet (SV-414), que « Normaliser » lit.

use std::path::Path;

use svarog_timeline::{MediaId, MixLevels, TimeRange};

use crate::domain::Error;
use crate::journal;
use crate::loudness::Loudness;
use crate::service::MediaService;

impl MediaService {
    /// La sonie du média `id` sur `range`, en temps du média, ou sur tout
    /// le média ; mesurée à chaque appel.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; ce que le
    /// mesureur refuse (`LoudnessMeter::measure_loudness`).
    pub fn loudness(&self, id: MediaId, range: Option<TimeRange>) -> Result<Loudness, Error> {
        let entry = self.info(id)?;
        let span = journal::operation!("loudness", entry.path, media_id = ?id);
        journal::timed(&span, || self.loudness.measure_loudness(entry, range))
    }

    /// La sonie intégrée et les crêtes vraies du mix rendu dans `input`
    /// (SV-450), mesurées à chaque appel.
    ///
    /// # Errors
    ///
    /// Ce que le mesureur refuse (`LoudnessMeter::measure_mix`).
    pub fn mix_levels(&self, input: &Path) -> Result<MixLevels, Error> {
        self.loudness.measure_mix(input)
    }
}
