//! Les silences d'un média du projet (SV-429), que « Couper les silences »
//! propose de retirer.
//!
//! **Sans cache**, comme la sonie : le seuil change d'une demande à
//! l'autre, et `silencedetect` ne fait que décoder le son, une ou deux
//! secondes pour une prise de dix minutes.

use svarog_timeline::{MediaId, TimeRange};

use crate::domain::{Error, SilenceThreshold};
use crate::journal;
use crate::service::MediaService;

impl MediaService {
    /// Les silences de tout le média `id` sous `threshold`, en temps du
    /// média, triés ; détectés à chaque appel.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; ce que le
    /// détecteur refuse (`SilenceDetector::detect_silences`).
    pub fn silences(
        &self,
        id: MediaId,
        threshold: SilenceThreshold,
    ) -> Result<Vec<TimeRange>, Error> {
        let entry = self.info(id)?;
        let span = journal::operation!("silences", entry.path, media_id = ?id);
        journal::timed(&span, || self.silences.detect_silences(entry, threshold))
    }
}
