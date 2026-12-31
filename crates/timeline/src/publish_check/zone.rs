//! Les textes et ce qu'ils couvrent (SV-477, SV-478) : la place qu'un
//! titre ou les sous-titres prennent à l'image, les zones à éviter — le
//! sujet d'un plan, que l'auteur nomme —, et une place qui les évite.
//!
//! **Tout se compte en pour cent de l'image**, comme les marges des
//! réseaux (`network.rs`) : `x` et `y` depuis le coin haut gauche.
//!
//! **La place d'un texte est estimée, pas mesurée** : le domaine ne lit pas
//! la police. Trois quarts du corps par capitale, trois cinquièmes par
//! minuscule, une ligne de 1,2 corps, la marge du fond autour ; de quoi
//! dire « ce titre couvre ce visage », pas de quoi le dessiner.

use crate::anchor::Anchor;
use crate::ids::{ClipId, LayerId};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::timeline::Timeline;

use super::network::Margins;

/// Un rectangle de l'image, en pour cent : son coin haut gauche, sa
/// largeur et sa hauteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Bord gauche.
    pub x: i64,
    /// Bord haut.
    pub y: i64,
    /// Largeur.
    pub w: i64,
    /// Hauteur.
    pub h: i64,
}

/// Une zone qu'aucun texte ne doit couvrir : partout, ou le temps d'un
/// plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Avoid {
    /// Où.
    pub area: Area,
    /// Le plan pendant lequel elle compte ; toute la vidéo sans plan.
    pub clip: Option<ClipId>,
    /// L'instant où elle compte, pour le cadre d'un sujet qui bouge
    /// (SV-486) : une image de son fichier de suivi ; toujours sans lui.
    pub during: Option<TimeRange>,
}

/// La bande des sous-titres incrustés : leur corps et leur marge du bas,
/// en pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubtitleBand {
    /// Corps.
    pub size_px: u32,
    /// Marge du bas.
    pub margin_px: u32,
}

/// Une place conseillée, en pour cent : celle du point d'ancrage d'un
/// titre, ou, sans calque, le bas des sous-titres au milieu de l'image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// Le titre déplacé ; `None` pour les sous-titres.
    pub layer: Option<LayerId>,
    /// Abscisse.
    pub x: i64,
    /// Ordonnée.
    pub y: i64,
}

impl Area {
    /// Vrai si les deux rectangles se recouvrent.
    #[must_use]
    pub const fn overlaps(&self, other: &Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// Vrai si le rectangle déborde d'un bord couvert par l'interface.
    const fn under(&self, margins: &Margins) -> bool {
        self.y < margins.top
            || self.y + self.h > 100 - margins.bottom
            || self.x + self.w > 100 - margins.right
    }
}

/// `ratio` en pour cent, arrondi vers le bas.
fn percent(ratio: Ratio) -> i64 {
    ratio.num() * 100 / i64::from(ratio.den().get())
}

/// `pixels` sur `of` en pour cent, arrondi vers le haut.
fn share(pixels: u32, of: u32) -> i64 {
    i64::from(pixels.saturating_mul(100).div_ceil(of.max(1)))
}

/// La place estimée de `layer` sur une image de `frame` pixels.
#[must_use]
pub(super) fn block(layer: &TextLayer, frame: (u32, u32)) -> Area {
    let (width, height) = extent(layer);
    let (w, h) = (share(width, frame.0), share(height, frame.1));
    let (x, y) = layer.position();
    let (x, y) = (percent(x), percent(y));
    let (left, top) = match layer.anchor {
        Anchor::TopLeft => (x, y),
        Anchor::TopCenter => (x - w / 2, y),
        Anchor::TopRight => (x - w, y),
        Anchor::CenterLeft => (x, y - h / 2),
        Anchor::Center => (x - w / 2, y - h / 2),
        Anchor::CenterRight => (x - w, y - h / 2),
        Anchor::BottomLeft => (x, y - h),
        Anchor::BottomCenter => (x - w / 2, y - h),
        Anchor::BottomRight => (x - w, y - h),
    };
    Area {
        x: left,
        y: top,
        w,
        h,
    }
}

/// La largeur et la hauteur estimées du texte de `layer`, son fond
/// compris, en pixels.
fn extent(layer: &TextLayer) -> (u32, u32) {
    let size = u32::from(layer.style.size_px);
    let glyph = |glyph: char| {
        if glyph.is_uppercase() {
            size * 3 / 4
        } else {
            size * 3 / 5
        }
    };
    let lines = layer.content().lines();
    let widest = lines
        .clone()
        .map(|line| line.chars().map(glyph).sum::<u32>())
        .max();
    let count = u32::try_from(lines.count().max(1)).unwrap_or(1);
    let pad = if layer.style.background.is_some() {
        2 * u32::from(layer.style.finish.box_padding_px)
    } else {
        0
    };
    (widest.unwrap_or(0) + pad, count * size * 6 / 5 + pad)
}

/// La place des sous-titres de `band` sur une image de `frame` pixels :
/// une ligne, sur 80 % de la largeur.
#[must_use]
pub(super) fn subtitle_block(band: SubtitleBand, frame: (u32, u32)) -> Area {
    let h = share(band.size_px * 6 / 5, frame.1);
    let bottom = 100 - share(band.margin_px, frame.1);
    Area {
        x: 10,
        y: bottom - h,
        w: 80,
        h,
    }
}

/// Les zones de `avoid` qui comptent pendant `range`.
pub(super) fn active(timeline: &Timeline, avoid: &[Avoid], range: TimeRange) -> Vec<Area> {
    avoid
        .iter()
        .filter(|zone| {
            zone.during.is_none_or(|during| meets(during, range))
                && zone.clip.is_none_or(|clip| {
                    timeline
                        .clip(clip)
                        .and_then(|(_, clip)| clip.timeline_range().ok())
                        .is_some_and(|shot| meets(shot, range))
                })
        })
        .map(|zone| zone.area)
        .collect()
}

/// Vrai si les deux intervalles se recouvrent.
fn meets(one: TimeRange, other: TimeRange) -> bool {
    one.start() < other.end() && other.start() < one.end()
}

/// Le coin haut gauche le plus proche de celui de `block` qui le garde
/// dans les `margins` et hors de `zones` : on descend puis on monte d'un
/// pour cent à la fois ; s'il n'y en a pas, la place dans les marges.
pub(super) fn suggest(block: Area, margins: Option<&Margins>, zones: &[Area]) -> (i64, i64) {
    let (x, start, free) = nearest(block, margins, zones);
    (x, free.unwrap_or(start))
}

/// L'abscisse de `block` gardée dans les `margins`, son ordonnée de
/// départ dans les marges, et la plus proche de celle-ci qui évite
/// `zones`, s'il y en a une.
pub(super) fn nearest(
    block: Area,
    margins: Option<&Margins>,
    zones: &[Area],
) -> (i64, i64, Option<i64>) {
    let (top, bottom, right) = margins.map_or((0, 0, 0), |m| (m.top, m.bottom, m.right));
    let x = block.x.clamp(0, (100 - right - block.w).max(0));
    let (low, high) = (top, (100 - bottom - block.h).max(top));
    let start = block.y.clamp(low, high);
    let free = |y: i64| {
        let moved = Area { x, y, ..block };
        zones.iter().all(|zone| !moved.overlaps(zone))
    };
    let found = (0..=100)
        .flat_map(|step| [start + step, start - step])
        .find(|y| (low..=high).contains(y) && free(*y));
    (x, start, found)
}

/// Vrai si `block` déborde sous l'interface de `margins` ou couvre une
/// des `zones`.
pub(super) fn covers(block: &Area, margins: Option<&Margins>, zones: &[Area]) -> bool {
    margins.is_some_and(|margins| block.under(margins))
        || zones.iter().any(|zone| block.overlaps(zone))
}
