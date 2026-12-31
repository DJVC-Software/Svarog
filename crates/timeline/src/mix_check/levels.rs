//! Ce que la mesure du mix rendu dit : sa sonie intégrée, et la crête
//! vraie de chaque trame de mesure.
//!
//! **La mesure vient de l'adaptateur**, qui fait rendre le son du montage
//! et le passe à `ebur128` : la sonie intégrée EBU R128 en dixièmes de
//! LUFS, et la crête vraie (suréchantillonnée, en dBTP) de chaque tranche
//! de [`PEAK_FRAME`] depuis le début. Le domaine en tire les alertes.
//!
//! **Les tranches au-dessus du plafond se regroupent** : un passage qui
//! sature une demi-seconde est une alerte, de son début à sa fin, avec la
//! plus haute crête qu'il atteint.

use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;

use super::{Alert, Defect, MixThresholds, between};

/// La durée d'une tranche de crête, en secondes (`num`, `den`) : celle des
/// trames qu'`ebur128` écrit.
pub const PEAK_FRAME: (i64, u32) = (1, 10);

/// Ce que la mesure du mix rendu a lu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixLevels {
    /// La sonie intégrée, en dixièmes de LUFS ; −700 pour un silence.
    pub integrated: i32,
    /// La crête vraie de chaque tranche de [`PEAK_FRAME`], en dixièmes de
    /// dBTP, depuis le début ; `None` pour une tranche silencieuse.
    pub frame_peaks: Vec<Option<i32>>,
}

impl MixLevels {
    /// La plus haute crête vraie du mix ; `None` pour un silence.
    #[must_use]
    pub fn true_peak(&self) -> Option<i32> {
        self.frame_peaks.iter().flatten().copied().max()
    }
}

/// Les alertes de `levels`, mesurées sur un mix de `duration` : la sonie
/// hors de la cible, sur tout le mix, puis chaque passage au-delà du
/// plafond, rogné à `duration`.
///
/// # Errors
///
/// [`Error::Overflow`] si une tranche sort de l'étendue des instants ;
/// [`Error::EmptyRange`] pour un mix sans durée.
pub fn level_alerts(
    levels: &MixLevels,
    duration: Timecode,
    thresholds: &MixThresholds,
) -> Result<Vec<Alert>, Error> {
    let mut alerts = Vec::new();
    let whole = TimeRange::new(Timecode::ZERO, duration)?;
    let off = (levels.integrated - thresholds.loudness_target).abs();
    if off > thresholds.loudness_tolerance {
        alerts.push(measured(
            Defect::Loudness {
                measured: levels.integrated,
            },
            whole,
        ));
    }
    let mut run: Option<(usize, i32)> = None;
    let peaks = levels.frame_peaks.iter().chain([&None]);
    for (rank, peak) in peaks.enumerate() {
        match (
            run,
            peak.filter(|peak| *peak > thresholds.true_peak_ceiling),
        ) {
            (None, Some(peak)) => run = Some((rank, peak)),
            (Some((from, top)), Some(peak)) => run = Some((from, top.max(peak))),
            (Some((from, top)), None) => {
                if let Some(range) = frames(from, rank, duration)? {
                    alerts.push(measured(Defect::TruePeak { measured: top }, range));
                }
                run = None;
            }
            (None, None) => {}
        }
    }
    Ok(alerts)
}

/// Une alerte de mesure : aucune piste, aucun clip.
const fn measured(defect: Defect, range: TimeRange) -> Alert {
    Alert {
        defect,
        range,
        tracks: Vec::new(),
        clips: Vec::new(),
    }
}

/// Les tranches `[from, to)`, rognées à `duration`.
fn frames(from: usize, to: usize, duration: Timecode) -> Result<Option<TimeRange>, Error> {
    // Saturer plutôt que refuser : au-delà de `i64::MAX` tranches, l'instant
    // est de toute façon rogné à `duration`.
    let at = |rank: usize| {
        let rank = i64::try_from(rank).unwrap_or(i64::MAX);
        Timecode::new(PEAK_FRAME.0, PEAK_FRAME.1)?.checked_mul(rank)
    };
    between(at(from)?.min(duration), at(to)?.min(duration))
}
