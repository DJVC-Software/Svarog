//! Les bruitages et leurs marqueurs : un bruitage se cale sur l'instant
//! qu'un marqueur désigne — le claquement d'une porte, un impact.
//!
//! **Le marqueur d'un bruitage est le plus proche de son début**, s'il en
//! est à moins de [`MixThresholds::effect_reach`]. Plus loin, le bruitage
//! n'a pas de marqueur, et rien ne se juge : un bruitage d'ambiance n'en a
//! jamais.
//!
//! L'alerte couvre l'écart, du plus tôt du marqueur et du début au plus
//! tard des deux : c'est le temps à rattraper.

use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;

use super::{Alert, Defect, MixThresholds, Placed, between};

/// Chaque bruitage à plus de `effect_offset` de son marqueur.
pub(super) fn astray(
    timeline: &Timeline,
    effects: &[Placed],
    thresholds: &MixThresholds,
) -> Result<Vec<Alert>, Error> {
    let marks: Vec<Timecode> = timeline.markers().iter().map(|marker| marker.at).collect();
    let mut alerts = Vec::new();
    for effect in effects {
        let start = effect.span.start();
        let Some(mark) = nearest(&marks, start)? else {
            continue;
        };
        let distance = distance(start, mark)?;
        if distance > thresholds.effect_reach || distance <= thresholds.effect_offset {
            continue;
        }
        if let Some(range) = between(start.min(mark), start.max(mark))? {
            alerts.push(Alert {
                defect: Defect::EffectOffMarker {
                    offset: start.checked_sub(mark)?,
                },
                range,
                tracks: vec![effect.track],
                clips: vec![effect.clip],
            });
        }
    }
    Ok(alerts)
}

/// Le marqueur de `marks`, triés, le plus proche de `at`.
fn nearest(marks: &[Timecode], at: Timecode) -> Result<Option<Timecode>, Error> {
    let after = marks.partition_point(|mark| *mark < at);
    let before = after.checked_sub(1).and_then(|rank| marks.get(rank));
    match (before, marks.get(after)) {
        (Some(before), Some(next)) => {
            let closer = distance(at, *before)? <= distance(at, *next)?;
            Ok(Some(if closer { *before } else { *next }))
        }
        (one, other) => Ok(one.or(other).copied()),
    }
}

/// L'écart entre `a` et `b`, positif.
fn distance(a: Timecode, b: Timecode) -> Result<Timecode, Error> {
    if a >= b {
        a.checked_sub(b)
    } else {
        b.checked_sub(a)
    }
}
