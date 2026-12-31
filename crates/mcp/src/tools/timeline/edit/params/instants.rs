//! Le `at` de `split` : un instant, ou une liste (SV-474). Couper une
//! suite d'images rendue d'un seul tenant en ses plans demandait un
//! `split` par coupe ; une liste les coupe en un appel, un pas
//! d'historique.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::Timecode;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::time;

use super::MAX_OPS;

/// Un instant de coupe, ou plusieurs.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(in crate::tools::timeline::edit) enum Instants {
    /// Un instant : `"num/den"`, `"HH:MM:SS.mmm"` ou secondes (`"2.5"`).
    One(String),
    /// Plusieurs, dans n'importe quel ordre, 256 au plus.
    Many(Vec<String>),
}

impl Instants {
    /// Les instants, jugés et rangés dans l'ordre de la piste.
    ///
    /// # Errors
    ///
    /// `invalid_time` sur un instant mal écrit ; `invalid_params` sur une
    /// liste vide ou de plus de 256 instants.
    pub(in crate::tools::timeline::edit) fn read(self) -> Result<Vec<Timecode>, ToolError> {
        let written = match self {
            Self::One(at) => vec![at],
            Self::Many(ats) => ats,
        };
        if written.is_empty() || written.len() > MAX_OPS {
            let message = format!("at : de 1 à {MAX_OPS} instants, {} donnés", written.len());
            return Err(
                tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": "at" }))
            );
        }
        let mut instants = written
            .iter()
            .map(|at| time::read(at, "at"))
            .collect::<Result<Vec<_>, _>>()?;
        instants.sort();
        Ok(instants)
    }
}
