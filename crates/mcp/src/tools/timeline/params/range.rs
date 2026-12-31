//! L'intervalle de la timeline à la frontière, partagé par les outils qui
//! en lisent un.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::TimeRange;

use crate::error::ToolError;
use crate::tools::time;

/// Intervalle de la timeline, dans la forme que le domaine écrit.
// Ouvert aux outils des autres domaines : `text_layer_edit` (SV-145) pose
// un calque sur un intervalle, et une seconde structure de la même forme
// finirait par en diverger — dans ses descriptions comme dans ses refus.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools) struct RangeParams {
    /// Premier instant lu, inclus : `"num/den"` (`"5/2"`),
    /// `"HH:MM:SS.mmm"` (`"00:00:02.500"`) ou secondes décimales en chaîne
    /// (`"2.5"`). Jamais un nombre JSON ni un compteur de trames.
    start: String,
    /// Longueur de l'intervalle, strictement positive, dans les mêmes trois
    /// formes que `start`. La fin, exclue, est `start + duration`.
    duration: String,
}

impl RangeParams {
    /// L'intervalle, lu par la grammaire de l'ADR 0007 et jugé par le
    /// domaine.
    ///
    /// # Errors
    ///
    /// `invalid_time` si une borne n'est écrite dans aucune des deux
    /// formes admises ; ce que le domaine refuse de l'intervalle.
    pub(in crate::tools) fn range(self) -> Result<TimeRange, ToolError> {
        let start = time::read(&self.start, "range.start")?;
        let duration = time::read(&self.duration, "range.duration")?;
        Ok(TimeRange::new(start, duration)?)
    }
}
