//! Les paramètres de `timeline_undo` et `timeline_redo` : un seul champ,
//! le même pour les deux (ADR 0007).
//!
//! `steps` est un [`NonZeroU32`] : zéro n'est pas un pas, et le schéma sait
//! l'exclure — le refus vient alors du routeur, `invalid_params`, sans que
//! l'outil ait à le juger. Le défaut est écrit par `serde`, que `schemars`
//! relit : `#[serde(default)]` seul publierait `null`, qui ne nomme aucune
//! valeur, et l'ADR demande que la valeur par défaut soit dans le schéma.
//!
//! Aucun maximum : le plafond réel est la profondeur gardée de
//! l'historique, fixée au câblage du binaire, et le refus est celui de
//! l'outil, `too_many_steps`, qui dit combien sont disponibles.

use std::num::NonZeroU32;

use rmcp::schemars;
use serde::Deserialize;

/// Un pas, quand l'appel n'en demande pas.
const ONE: NonZeroU32 = match NonZeroU32::new(1) {
    Some(steps) => steps,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Ce que le schéma publie sous `default`, et ce que `serde` met quand
/// `steps` est absent.
#[expect(
    clippy::unnecessary_wraps,
    reason = "serde exige le type du champ, et schemars publie ce qu'elle rend"
)]
fn default_steps() -> Option<NonZeroU32> {
    Some(ONE)
}

/// Paramètres de `timeline_undo` et de `timeline_redo`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct StepsParams {
    /// Nombre d'entrées d'historique à parcourir, au moins 1 ; 1 par
    /// défaut. Ce sont des écritures effectives : une opération qui n'a
    /// rien écrit n'en est pas une.
    #[serde(default = "default_steps")]
    steps: Option<NonZeroU32>,
}

impl StepsParams {
    /// Le nombre de pas demandé, ou celui par défaut.
    pub(super) fn steps(&self) -> usize {
        let steps = self.steps.unwrap_or(ONE).get();
        // `try_from` n'échoue que sur une cible 16 bits, où le compte
        // dépasserait de toute façon ce que l'historique porte.
        usize::try_from(steps).unwrap_or(usize::MAX)
    }
}
