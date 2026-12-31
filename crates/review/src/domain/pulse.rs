//! Les temps forts d'une musique, portés sur la timeline (SV-432) : le
//! serveur les rend en temps de la source (`media_analyze`, op `beats`),
//! la timeline les dessine et l'aimant s'y accroche en temps de piste.
//!
//! Pur : un temps fort de la source tombe sur la piste à
//! `position + (instant − début de la source) / vitesse`, en rationnels
//! exacts ; seuls ceux que le clip joue y tombent.

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

use super::Block;

/// Ce que l'aimant de la timeline prend de la musique (SV-452) : chaque
/// temps, les seuls débuts de mesure, ou rien.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicSnap {
    /// Chaque temps, débuts de mesure compris.
    #[default]
    Beats,
    /// Les débuts de mesure.
    Bars,
    /// Rien de la musique : les bords et la tête seulement.
    Off,
}

impl MusicSnap {
    /// Les trois, dans l'ordre où Réglages les propose.
    pub const ALL: [Self; 3] = [Self::Beats, Self::Bars, Self::Off];

    /// Le nom que Réglages montre.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Beats => "Temps",
            Self::Bars => "Mesures",
            Self::Off => "Rien",
        }
    }
}

/// Les temps forts `bars` de la source de `block` que le clip joue, en
/// temps de piste, dans l'ordre ; aucun pour un calque.
#[must_use]
pub fn bars_on(block: &Block, bars: &[Timecode]) -> Vec<Timecode> {
    let Some(source) = block.source else {
        return Vec::new();
    };
    let played = |offset: Timecode| match block.speed {
        Some(speed) => offset.checked_div(speed).ok(),
        None => Some(offset),
    };
    bars.iter()
        .filter(|bar| source.contains(**bar))
        .filter_map(|bar| {
            let offset = played(bar.checked_sub(source.start()).ok()?)?;
            block.span.start().checked_add(offset).ok()
        })
        .filter(|at| block.span.contains(*at))
        .collect()
}

#[cfg(test)]
mod tests;
