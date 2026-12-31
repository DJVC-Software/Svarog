//! Les seuils du contrôle du mix (SV-450), tels que `timeline_inspect`
//! les reçoit : chacun facultatif, sa valeur par défaut dans sa
//! description, celle de [`MixThresholds::default`].
//!
//! Les niveaux sont des entiers de décibels (`-14`, `-1`, `9`) : un
//! dixième ne change rien à ce qu'un réglage de mix vise, et un entier se
//! recopie sans flottant. Les durées suivent la grammaire du temps
//! (ADR 0007, ADR 0020).

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Master, MixThresholds, Timecode};

use crate::error::ToolError;
use crate::tools::time;

/// Les seuils du contrôle ; un seuil absent garde sa valeur par défaut.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline) struct ThresholdsParams {
    /// Le plus long blanc admis entre deux répliques ; `"0.4"` par défaut.
    #[serde(default)]
    gap: Option<String>,
    /// La sonie intégrée visée, en LUFS entiers ; −14 par défaut.
    #[serde(default)]
    loudness_lufs: Option<i16>,
    /// L'écart admis autour de la cible, en LU entiers ; 1 par défaut.
    #[serde(default)]
    #[schemars(range(min = 0))]
    loudness_tolerance_lu: Option<i16>,
    /// La crête vraie à ne pas dépasser, en dBTP entiers ; −1 par défaut.
    #[serde(default)]
    true_peak_dbtp: Option<i16>,
    /// De combien la musique doit baisser sous la voix, en dB entiers ; 9
    /// par défaut, la baisse d'un ducking posé sans depth.
    #[serde(default)]
    #[schemars(range(min = 0))]
    music_drop_db: Option<i16>,
    /// Le plus grand écart admis entre un bruitage et son marqueur ;
    /// `"0.04"` par défaut.
    #[serde(default)]
    effect_offset: Option<String>,
    /// Jusqu'où un marqueur est celui d'un bruitage ; `"0.5"` par défaut.
    #[serde(default)]
    effect_reach: Option<String>,
}

impl ThresholdsParams {
    /// Les seuils, ceux qui manquent pris de `base`.
    ///
    /// # Errors
    ///
    /// `invalid_time` si une durée n'est écrite dans aucune forme admise.
    pub(in crate::tools::timeline) fn thresholds(
        &self,
        base: MixThresholds,
    ) -> Result<MixThresholds, ToolError> {
        let time = |written: &Option<String>, name, fallback| -> Result<Timecode, ToolError> {
            written
                .as_deref()
                .map_or(Ok(fallback), |text| time::read(text, name))
        };
        let tenths = |db: Option<i16>, fallback| db.map_or(fallback, |db| i32::from(db) * 10);
        Ok(MixThresholds {
            gap: time(&self.gap, "thresholds.gap", base.gap)?,
            loudness_target: tenths(self.loudness_lufs, base.loudness_target),
            loudness_tolerance: tenths(self.loudness_tolerance_lu, base.loudness_tolerance),
            true_peak_ceiling: tenths(self.true_peak_dbtp, base.true_peak_ceiling),
            music_drop: self.music_drop_db.map_or(base.music_drop, i32::from),
            effect_offset: time(
                &self.effect_offset,
                "thresholds.effect_offset",
                base.effect_offset,
            )?,
            effect_reach: time(
                &self.effect_reach,
                "thresholds.effect_reach",
                base.effect_reach,
            )?,
        })
    }
}

/// Les seuils par défaut sous `master` (SV-475) : le contrôle mesure le
/// son après master, et juge sa sonie contre la cible que le master tient
/// et ses crêtes contre son plafond. Une sonie que le master corrige n'est
/// donc plus signalée ; un seuil écrit par l'appel gagne encore.
pub(in crate::tools::timeline) fn mastered(master: Master) -> MixThresholds {
    let base = MixThresholds::default();
    MixThresholds {
        loudness_target: master.lufs().unwrap_or(base.loudness_target),
        true_peak_ceiling: master.true_peak().unwrap_or(base.true_peak_ceiling),
        ..base
    }
}
