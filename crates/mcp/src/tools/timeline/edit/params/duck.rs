//! Le champ `duck` de `set_track` (SV-414) : la piste baisse de `depth`
//! dB pendant les clips de la piste `under`, puis revient ; `depth: 0`
//! retire le ducking. Sans `depth`, la baisse par défaut,
//! [`Duck::DEFAULT_DEPTH`], celle que le contrôle `music_not_ducked` exige
//! (SV-474).

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{Depth, Duck, Error, Level, Timeline};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::tracks::TrackRef;

/// Les deux champs qui désignent la piste qui parle.
const UNDER: (&str, &str) = ("duck.under", "duck.under_track");

/// Le ducking d'une piste sous une autre.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct DuckParams {
    /// La piste qui parle, forme décimale de son identifiant ; elle ou
    /// `under_track` est requise, sauf pour retirer le ducking.
    #[serde(default)]
    under: Option<String>,
    /// La piste qui parle, par son nom exact (`"Voix"`), à la place de
    /// `under`.
    #[serde(default)]
    under_track: Option<String>,
    /// De combien la piste baisse pendant les clips de `under`, en
    /// décibels, de `1` à `30` ; `0` retire le ducking. Absente, la baisse
    /// que le contrôle du mix exige par défaut (`music_drop_db`).
    #[serde(default)]
    #[schemars(range(min = 0, max = 30))]
    depth: Option<i32>,
}

/// Le ducking que l'appel décrit, la piste qui parle encore à résoudre.
pub(in crate::tools::timeline::edit) struct PendingDuck {
    /// La piste qui parle.
    under: TrackRef,
    /// De combien la piste baisse.
    depth: Depth,
}

impl PendingDuck {
    /// Le ducking du domaine, la piste qui parle trouvée sur `timeline`.
    ///
    /// # Errors
    ///
    /// Ce que le domaine refuse du nom de la piste.
    pub(in crate::tools::timeline::edit) fn resolve(
        &self,
        timeline: &Timeline,
    ) -> Result<Duck, Error> {
        Ok(Duck {
            under: self.under.resolve(timeline)?,
            depth: self.depth,
        })
    }
}

impl DuckParams {
    /// Le ducking que l'appel décrit ; `None` pour le retirer.
    ///
    /// # Errors
    ///
    /// `invalid_params` sur une profondeur hors bornes ; ceux de
    /// [`TrackRef::read`] sur `under` et `under_track`.
    pub(in crate::tools::timeline::edit) fn duck(self) -> Result<Option<PendingDuck>, ToolError> {
        let depth = self.depth.unwrap_or(Duck::DEFAULT_DEPTH.value());
        if depth == 0 {
            return Ok(None);
        }
        let refused = |message: String, parameter: &str| {
            tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": parameter }))
        };
        let depth = Level::new(depth)
            .map_err(|refusal| refused(format!("duck.depth : {refusal}"), "duck.depth"))?;
        let under = TrackRef::read(self.under.as_deref(), self.under_track, UNDER)?;
        Ok(Some(PendingDuck { under, depth }))
    }
}
