//! Le temps OTIO relu — `RationalTime.1`, `TimeRange.1` — vers [`Timecode`].
//!
//! Un instant OTIO vaut `value / rate` secondes : une division, faite par le
//! domaine sur des entiers exacts, jamais une multiplication par un inverse
//! flottant. Les deux nombres arrivent sous n'importe laquelle de leurs
//! formes (`number.rs`) ; ici la cadence devient un [`Ratio`], ce qui donne
//! au passage les deux refus qu'elle mérite : le négatif à la construction,
//! le zéro à la division.
//!
//! Aucune des deux structures ne refuse un champ inconnu, et c'est mesuré :
//! `opentimelineio` 0.18.1 ajoute `color` aux items, `available_image_bounds`
//! aux références, `enabled` aux effets, et `OTIO_SCHEMA` est lui-même un
//! champ que ces structures ne lisent pas — le nom et la version du schéma
//! se jugent à l'entrée de chaque objet, pas ici.
//!
//! Un `TimeRange` se lit en trois questions distinctes parce que le fichier
//! en porte deux sortes : l'intervalle d'un clip, que le domaine accepte, et
//! l'instant sans durée d'un marqueur, que [`svarog_timeline::TimeRange`]
//! refuse à juste titre. Lire d'abord, juger ensuite.

use serde::Deserialize;
use serde_json::Number;
use svarog_timeline::{Ratio, Timecode};

use super::number;
use crate::error::Error;

/// `RationalTime.1` : `value / rate` secondes, deux nombres JSON
/// quelconques.
#[derive(Debug, Deserialize)]
pub(super) struct RationalTime {
    rate: Number,
    value: Number,
}

impl RationalTime {
    /// L'instant ou la durée en secondes, exact ; `at` est l'endroit de cet
    /// instant dans le document, et chacun de ses deux nombres y ajoute son nom.
    ///
    /// # Errors
    ///
    /// [`Error::OtioInexactTime`] si l'un des deux nombres n'est pas une
    /// fraction exacte ; [`Error::OtioImportTime`] si la cadence est nulle
    /// ou négative, ou si le quotient sort de l'étendue de [`Timecode`].
    pub(super) fn seconds(&self, at: &str) -> Result<Timecode, Error> {
        let (value, base) = number::fraction(&self.value, &format!("{at}.value"))?;
        let (rate, rate_base) = number::fraction(&self.rate, &format!("{at}.rate"))?;
        let ticks = Timecode::new(value, base).map_err(refusal(at))?;
        let rate = Ratio::new(rate, rate_base).map_err(refusal(at))?;
        ticks.checked_div(rate).map_err(refusal(at))
    }
}

/// `TimeRange.1` : un début et une durée, chacun un `RationalTime.1`.
#[derive(Debug, Deserialize)]
pub(super) struct TimeRange {
    start_time: RationalTime,
    duration: RationalTime,
}

impl TimeRange {
    /// Le premier instant de l'intervalle lu à `at`.
    ///
    /// # Errors
    ///
    /// Celles de [`RationalTime::seconds`].
    pub(super) fn start(&self, at: &str) -> Result<Timecode, Error> {
        self.start_time.seconds(&format!("{at}.start_time"))
    }

    /// La longueur de l'intervalle lu à `at`, nulle pour un instant.
    ///
    /// # Errors
    ///
    /// Celles de [`RationalTime::seconds`].
    pub(super) fn duration(&self, at: &str) -> Result<Timecode, Error> {
        self.duration.seconds(&format!("{at}.duration"))
    }

    /// L'intervalle tel que le domaine le tient.
    ///
    /// # Errors
    ///
    /// Celles de [`RationalTime::seconds`] ; [`Error::OtioImportTime`] si la
    /// durée est nulle ou négative, ou si la borne de fin déborde.
    pub(super) fn bounds(&self, at: &str) -> Result<svarog_timeline::TimeRange, Error> {
        let bounds = svarog_timeline::TimeRange::new(self.start(at)?, self.duration(at)?);
        bounds.map_err(refusal(at))
    }
}

/// Le refus du domaine du temps à l'endroit `at` du document, tel que le fichier
/// l'a provoqué.
///
/// Visible de toute la lecture : une durée de trou, une somme de décalages, une
/// emprise de clip passent par les mêmes règles que les instants de ce module.
///
/// Rend une fermeture plutôt qu'une erreur : les appelants l'écrivent tous en
/// `map_err`, et leur faire nommer la place à chaque bras y remettrait la
/// construction de l'erreur que ce module tient pour eux.
pub(super) fn refusal(at: &str) -> impl Fn(svarog_timeline::Error) -> Error + '_ {
    move |source| Error::OtioImportTime {
        at: at.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests;
