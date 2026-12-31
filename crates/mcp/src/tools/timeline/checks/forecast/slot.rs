//! Le créneau prévu (SV-480) : quand l'auteur compte publier, que la
//! prévision prend pour le jour et l'heure au lieu de leur moyenne sur
//! ses posts, et auquel le levier du créneau se compare.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

/// Les jours, du lundi au dimanche, tels que l'agent les écrit.
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Un jour de la semaine.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline) enum DayParams {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// Le créneau prévu : le jour, et l'heure ronde à Paris.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline) struct SlotParams {
    /// Le jour : `monday` … `sunday`.
    day: DayParams,
    /// L'heure, à Paris, de 0 à 23 : `19` pour « vers 19 h ».
    #[schemars(range(min = 0, max = 23))]
    hour: u8,
}

/// Le créneau prévu, jugé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tools::timeline) struct Slot {
    /// Depuis lundi (0).
    pub(in crate::tools::timeline) day: usize,
    pub(in crate::tools::timeline) hour: u8,
}

impl SlotParams {
    /// Le créneau.
    ///
    /// # Errors
    ///
    /// `invalid_params` pour une heure au-delà de 23.
    pub(in crate::tools::timeline) fn slot(self) -> Result<Slot, ToolError> {
        if self.hour > 23 {
            return Err(tool_error(
                INVALID_PARAMS,
                format!("slot.hour va de 0 à 23, pas {}", self.hour),
            ));
        }
        Ok(Slot {
            day: self.day as usize,
            hour: self.hour,
        })
    }
}

/// Un créneau dans la réponse : `{ day, hour }`, l'heure où commence sa
/// tranche.
pub(super) fn written(day: usize, hour: f64) -> Option<Value> {
    let day = DAYS.get(day)?;
    let hour = (0..24_u8).find(|whole| (f64::from(*whole) - hour).abs() < 0.5)?;
    Some(json!({ "day": day, "hour": hour }))
}
