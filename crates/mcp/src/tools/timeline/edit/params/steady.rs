//! Le champ `stabilization` de `set_clip` (SV-522) : la stabilisation
//! d'un clip, en un objet de la forme de `color` — un champ, un pas,
//! chaque membre absent gardé, une borne dépassée en `invalid_params`.
//!
//! **`cancel` arrête l'analyse, et rien d'autre** : c'est le bouton
//! « Annuler » de la section de l'inspecteur. Il ne s'écrit pas à
//! l'historique, et ne se porte pas avec un réglage : on ne saurait pas
//! si l'appelant voulait l'arrêt ou le réglage, qui relance l'analyse.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Edges, Shakiness, Smoothing, Stabilization};

use super::setting::ClipSetting;
use super::transform::member;
use crate::error::adapter::{EMPTY_UPDATE, EXCLUSIVE_PARAMS};
use crate::error::{ToolError, tool_error};

/// Ce qui remplit les bords découverts par la stabilisation.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum EdgesParams {
    /// Du noir.
    Black,
    /// L'image précédente.
    Keep,
}

/// La stabilisation d'un clip vidéo ; chaque membre absent garde sa
/// valeur. Régler relance l'analyse si elle a échoué ou a été annulée.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SteadyParams {
    /// Stabiliser (`true`) ou non.
    #[serde(default)]
    enabled: Option<bool>,
    /// Force de l'analyse, de `1` (tremblement léger) à `10` (caméra qui
    /// secoue fort) ; la changer relance l'analyse.
    #[serde(default)]
    #[schemars(range(min = 1, max = 10))]
    shakiness: Option<i32>,
    /// Lissage, en trames de part et d'autre, de `1` à `60`.
    #[serde(default)]
    #[schemars(range(min = 1, max = 60))]
    smoothing: Option<i32>,
    /// Les bords découverts : `black` ou `keep` (l'image précédente).
    #[serde(default)]
    edges: Option<EdgesParams>,
    /// Zoomer juste assez pour cacher les bords découverts.
    #[serde(default)]
    zoom: Option<bool>,
    /// `true` seul : arrêter l'analyse en cours du média du clip.
    #[serde(default)]
    cancel: bool,
}

/// Ce qu'un appel change de la stabilisation : chaque membre nommé, déjà
/// borné.
#[derive(Clone, Copy)]
pub(in crate::tools::timeline::edit) struct SteadyPatch {
    enabled: Option<bool>,
    shakiness: Option<Shakiness>,
    smoothing: Option<Smoothing>,
    edges: Option<Edges>,
    zoom: Option<bool>,
}

impl SteadyParams {
    /// Le réglage que l'appel décrit, ou l'arrêt de l'analyse.
    ///
    /// # Errors
    ///
    /// `empty_update` sans membre ; `exclusive_params` pour `cancel` avec
    /// un membre ; `invalid_params` hors bornes.
    pub(in crate::tools::timeline::edit) fn setting(self) -> Result<ClipSetting, ToolError> {
        let patch = SteadyPatch {
            enabled: self.enabled,
            shakiness: member("stabilization", self.shakiness, "shakiness")?,
            smoothing: member("stabilization", self.smoothing, "smoothing")?,
            edges: self.edges.map(|edges| match edges {
                EdgesParams::Black => Edges::Black,
                EdgesParams::Keep => Edges::Keep,
            }),
            zoom: self.zoom,
        };
        let named = patch.enabled.is_some()
            || patch.shakiness.is_some()
            || patch.smoothing.is_some()
            || patch.edges.is_some()
            || patch.zoom.is_some();
        match (self.cancel, named) {
            (true, false) => Ok(ClipSetting::Steady(None)),
            (true, true) => Err(tool_error(
                EXCLUSIVE_PARAMS,
                "stabilization.cancel : rien d'autre avec l'annulation",
            )
            .with_details(serde_json::json!({ "parameter": "stabilization.cancel" }))),
            (false, false) => Err(tool_error(
                EMPTY_UPDATE,
                "stabilization sans membre à changer",
            )),
            (false, true) => Ok(ClipSetting::Steady(Some(patch))),
        }
    }
}

impl SteadyPatch {
    /// `base` dont chaque membre nommé par l'appel est remplacé.
    pub(in crate::tools::timeline::edit) fn over(self, base: Stabilization) -> Stabilization {
        Stabilization {
            enabled: self.enabled.unwrap_or(base.enabled),
            shakiness: self.shakiness.unwrap_or(base.shakiness),
            smoothing: self.smoothing.unwrap_or(base.smoothing),
            edges: self.edges.unwrap_or(base.edges),
            zoom: self.zoom.unwrap_or(base.zoom),
        }
    }
}
