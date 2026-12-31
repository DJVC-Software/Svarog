//! `snap: "frame"` (SV-474) : les temps hors trame d'une pose arrondis à
//! la trame la plus proche, au lieu du refus `off_frame`.
//!
//! Un agent qui pense en secondes (« 0.48 ») sur une timeline à 24 i/s
//! tombe entre deux trames presque à chaque pose : le refus nommait la
//! trame à reprendre, un aller-retour par temps. L'arrondi est demandé,
//! jamais implicite : `off_frame` reste le défaut, parce qu'un temps qui
//! bouge sans qu'on l'ait demandé désaccorde une coupe calée à l'oreille.
//!
//! **Tous les temps de la pose**, pas seulement sa position : début et
//! durée de la source, durée d'un arrêt sur image, intervalle d'un calque.
//! La réponse dit l'écart le plus grand appliqué (`max_offset`, en
//! secondes, sans signe) : un écart d'une demi-trame dit qu'un temps
//! était loin de la grille.

use serde_json::{Value, json};
use svarog_timeline::{Error, FrameRate, TimeRange, Timecode};

use crate::tools::time;

use super::nearest_frame;

/// L'arrondi des temps d'une pose, et le plus grand écart appliqué.
pub(crate) struct Rounding {
    rate: FrameRate,
    max: Timecode,
}

impl Rounding {
    /// Un arrondi à la cadence `rate`, aucun écart encore.
    pub(crate) const fn new(rate: FrameRate) -> Self {
        Self {
            rate,
            max: Timecode::ZERO,
        }
    }

    /// `time` sur la trame la plus proche, la suivante à égalité.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la trame sort de l'étendue des instants.
    pub(crate) fn time(&mut self, time: Timecode) -> Result<Timecode, Error> {
        let rounded = nearest_frame(time, self.rate)?;
        let offset = if rounded < time {
            time.checked_sub(rounded)?
        } else {
            rounded.checked_sub(time)?
        };
        self.max = self.max.max(offset);
        Ok(rounded)
    }

    /// `range`, son début et sa durée chacun sur la trame la plus proche.
    ///
    /// # Errors
    ///
    /// Ceux de [`Rounding::time`] ; ce que [`TimeRange::new`] refuse, une
    /// durée arrondie à zéro par exemple.
    pub(crate) fn range(&mut self, range: TimeRange) -> Result<TimeRange, Error> {
        let start = self.time(range.start())?;
        let duration = self.time(range.duration())?;
        TimeRange::new(start, duration)
    }

    /// Ce que la réponse en dit, dans `snapped` : `to: "frame"` et l'écart
    /// le plus grand.
    pub(crate) fn report(&self) -> Value {
        json!({ "to": "frame", "max_offset": time::compact(self.max) })
    }
}
