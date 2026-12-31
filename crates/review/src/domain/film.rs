//! La bande d'images d'un clip vidéo (SV-395) : où se pose chaque case le
//! long du clip, et l'instant de sa source qu'elle montre.
//!
//! **Les cases partent du début du clip**, d'une largeur fixe en pixels :
//! la vue de la timeline les place, et un clip commencé avant le bord
//! gauche garde les siennes au même endroit quand on fait défiler.
//!
//! **L'instant d'une case tombe sur une grille de la source** dont le pas
//! est une puissance de deux de [`UNIT`] : le plus petit qui couvre au
//! moins la durée de source d'une case. Zoomer d'un cran double ou divise
//! le pas par deux, et les instants de la grille la plus lâche sont aussi
//! sur la plus serrée : un zoom réutilise les images déjà reçues au lieu
//! d'en redemander de toutes neuves. Le
//! début du clip, s'il tombe entre deux points de la grille, borne
//! l'instant d'en bas : une case ne montre jamais ce que le clip ne joue
//! pas.
//!
//! **Seules les cases que la vue montre se calculent**, au plus [`MOST`]
//! par clip : un clip d'une heure ne coûte que ce qu'on en voit.

use svarog_timeline::{TimeRange, Timecode};

use super::scene::Block;
use super::view::Viewport;

/// Le pas le plus fin de la grille : 1/16 s, sous la durée d'une trame à
/// 25 i/s près ; une case plus étroite montre la même image que sa voisine.
const UNIT: u32 = 16;

/// Le plus de cases qu'un clip calcule pour une image.
const MOST: i64 = 256;

/// Une case de la bande : l'intervalle de la timeline qu'elle couvre, coupé
/// à la fin du clip, et l'instant de la source qu'elle montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// L'intervalle de la timeline sous la case.
    pub span: TimeRange,
    /// L'instant de la source montré, sur la grille.
    pub at: Timecode,
}

/// Comment la vue filme : son échelle, la largeur d'une case en pixels, et
/// ce qu'elle montre de la timeline.
#[derive(Debug, Clone, Copy)]
pub struct Filming {
    /// L'échelle de la vue.
    pub view: Viewport,
    /// La largeur d'une case, en pixels.
    pub cell: u32,
    /// L'intervalle que la vue montre.
    pub visible: TimeRange,
}

/// Les cases de `block` que `filming` montre ; aucune pour un calque, qui
/// ne lit aucune source.
#[must_use]
pub fn cells(block: &Block, filming: &Filming) -> Vec<Cell> {
    let (Some(source), Some(speed)) = (block.source, block.speed) else {
        return Vec::new();
    };
    let width = filming
        .view
        .span_of(i32::try_from(filming.cell).unwrap_or(i32::MAX));
    if width <= Timecode::ZERO {
        return Vec::new();
    }
    let span = block.span;
    let end = span.end().min(filming.visible.end());
    let skipped = filming
        .visible
        .start()
        .checked_sub(span.start())
        .map_or(0, |ahead| quotient(ahead, width).max(0));
    let step = grid(width.checked_mul_ratio(speed).unwrap_or(width));
    (skipped..skipped.saturating_add(MOST))
        .map_while(|nth| {
            let from = span
                .start()
                .checked_add(width.checked_mul(nth).ok()?)
                .ok()?;
            (from < end).then_some(from)
        })
        .filter_map(|from| {
            let till = from.checked_add(width).ok()?.min(span.end());
            let played = from.checked_sub(span.start()).ok()?;
            let at = source
                .start()
                .checked_add(played.checked_mul_ratio(speed).ok()?)
                .ok()?;
            Some(Cell {
                span: TimeRange::new(from, till.checked_sub(from).ok()?).ok()?,
                at: on_grid(at, step).max(source.start()),
            })
        })
        .collect()
}

/// L'exposant du pas de grille : le plus petit `k` tel que `2^k / UNIT`
/// secondes couvre au moins `least`.
fn grid(least: Timecode) -> u32 {
    (0..40)
        .find(|&k| Timecode::new(1_i64 << k, UNIT).is_ok_and(|step| step >= least))
        .unwrap_or(40)
}

/// `at` ramené au point de la grille `2^k / UNIT` s qui ne le suit pas.
fn on_grid(at: Timecode, k: u32) -> Timecode {
    // at = n/d s ; un pas fait 2^k/16 s ; le rang est ⌊16·n / (d·2^k)⌋.
    // 16·n tient dans un i128, d·2^k aussi (d < 2^32, k < 40).
    let rank =
        (i128::from(at.num()) * i128::from(UNIT)).div_euclid(i128::from(at.den().get()) << k);
    i64::try_from(rank << k)
        .ok()
        .and_then(|ticks| Timecode::new(ticks, UNIT).ok())
        .unwrap_or(at)
}

/// ⌊`a` / `b`⌋, `b` strictement positif.
fn quotient(a: Timecode, b: Timecode) -> i64 {
    let top = i128::from(a.num()) * i128::from(b.den().get());
    let bottom = i128::from(b.num()) * i128::from(a.den().get());
    i64::try_from(top.div_euclid(bottom)).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests;
