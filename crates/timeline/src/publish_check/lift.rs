//! Les sous-titres qui s'écartent d'un sujet qui bouge (SV-486) : une
//! hauteur par réplique, la plus proche de sa place normale qui évite le
//! cadre du sujet sur toute sa durée, dans les marges du réseau.
//!
//! **Une hauteur pour toute la réplique** : elle ne saute pas d'une image
//! à l'autre. Toutes les zones qui comptent pendant la réplique — chaque
//! image du suivi qui la touche — sont évitées à la fois.
//!
//! **Sans place libre, la moins couvrante** : celle où la réplique
//! recouvre le moins le sujet, la plus proche à égalité ; `clear` le dit
//! faux, et l'adaptateur en avertit.
//!
//! **La place d'une réplique vient de l'adaptateur** : il la mesure sur le
//! plan des sous-titres (SV-479), que le domaine ne sait pas composer.

use crate::mix_check::{Alert, Defect};
use crate::range::TimeRange;
use crate::timeline::Timeline;

use super::network::{Margins, Network};
use super::zone::{self, Area, Avoid};

/// Une réplique incrustée : son temps, et la place qu'elle prend à sa
/// hauteur normale, en pour cent de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caption {
    /// Quand elle s'affiche.
    pub range: TimeRange,
    /// Où, à la marge du style.
    pub block: Area,
}

/// La hauteur choisie pour une réplique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lift {
    /// Quand elle s'affiche.
    pub range: TimeRange,
    /// Le bas du texte, en pour cent de la hauteur depuis le haut.
    pub bottom: i64,
    /// Faux si aucune hauteur des marges n'évite le sujet : `bottom` est
    /// alors celle qui le couvre le moins.
    pub clear: bool,
}

/// La hauteur de chaque réplique de `captions` hors des zones de `avoid`
/// qui comptent pendant elle, dans les marges de `network`.
#[must_use]
pub fn lift(
    timeline: &Timeline,
    captions: &[Caption],
    avoid: &[Avoid],
    network: Option<Network>,
) -> Vec<Lift> {
    let margins = network.and_then(Network::margins);
    captions
        .iter()
        .map(|caption| {
            let zones = zone::active(timeline, avoid, caption.range);
            let block = caption.block;
            let (_, start, free) = zone::nearest(block, margins.as_ref(), &zones);
            let top = free.unwrap_or_else(|| least(block, margins.as_ref(), &zones, start));
            Lift {
                range: caption.range,
                bottom: top + block.h,
                clear: free.is_some(),
            }
        })
        .collect()
}

/// Une alerte `subtitles_over_subject` par réplique de `captions` qui
/// couvre, pendant qu'elle s'affiche, le cadre d'un sujet qui bouge.
#[must_use]
pub fn caption_alerts(timeline: &Timeline, captions: &[Caption], avoid: &[Avoid]) -> Vec<Alert> {
    let mut alerts = Vec::new();
    for caption in captions {
        let touched = avoid.iter().filter(|avoid| {
            avoid.during.is_some()
                && zone::active(timeline, std::slice::from_ref(*avoid), caption.range)
                    .iter()
                    .any(|area| caption.block.overlaps(area))
        });
        let mut clips: Vec<_> = touched.clone().filter_map(|avoid| avoid.clip).collect();
        clips.dedup();
        if touched.count() > 0 {
            alerts.push(Alert {
                defect: Defect::SubtitlesOverSubject,
                range: caption.range,
                tracks: Vec::new(),
                clips,
            });
        }
    }
    alerts
}

/// Le haut, dans les marges, où `block` couvre le moins `zones` ; le plus
/// proche de `start` à égalité.
fn least(block: Area, margins: Option<&Margins>, zones: &[Area], start: i64) -> i64 {
    let (top, bottom) = margins.map_or((0, 0), |m| (m.top, m.bottom));
    let high = (100 - bottom - block.h).max(top);
    (top..=high)
        .min_by_key(|y| {
            let moved = Area { y: *y, ..block };
            let covered: i64 = zones.iter().map(|zone| shared(&moved, zone)).sum();
            (covered, (y - start).abs())
        })
        .unwrap_or(start)
}

/// L'aire que les deux rectangles partagent.
fn shared(one: &Area, other: &Area) -> i64 {
    let w = (one.x + one.w).min(other.x + other.w) - one.x.max(other.x);
    let h = (one.y + one.h).min(other.y + other.h) - one.y.max(other.y);
    w.max(0) * h.max(0)
}
