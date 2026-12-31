//! Le corps d'un calque qui change d'une image à l'autre (SV-516) : une
//! image du geste, un nœud, à corps fixe.
//!
//! **Pourquoi.** Le ffmpeg `8.0.1-3ubuntu2` d'Ubuntu 26.04 meurt en
//! SIGSEGV dès que le `fontsize` d'un `drawtext` change d'une trame à
//! l'autre : mesuré, `fontsize=40+t` plante, `40+0*t` rend, et trois
//! nœuds de corps fixes différents, visibles chacun à son tour, rendent
//! aussi. Le pop et le zoom (`motion.rs`) ne font donc plus varier le
//! corps d'un nœud : chaque image du geste a le sien, où l'expression du
//! corps prend pour `t` l'instant de cette image, et le reste du calque
//! un nœud au corps posé. L'image rendue est celle de ffmpeg 9, qui
//! réévalue le corps à chaque trame : la même expression, au même
//! instant.
//!
//! **Les fenêtres.** Le nœud de l'image `k` est visible sur une image
//! centrée sur son instant `k/r`, `[k/r - 1/2r, k/r + 1/2r)` : les
//! fenêtres se touchent sans se chevaucher, et une trame tombe dans une
//! seule, même hors de la grille. Le nœud au corps posé prend le reste,
//! par le complément exact des mêmes bornes écrites.
//!
//! **Une branche par morceau, pas par image.** Un fond arrondi ou une
//! ombre douce garde sa branche unique (`split`, `trim`, toile,
//! `overlay`), et ce sont les `drawtext` de ses images qui se suivent
//! sur sa toile.
//! Mesuré sur ffmpeg 9.0.3 : une branche par image des trois pops de
//! l'épisode de `montage whole` fige le rendu à la configuration du
//! graphe, la même chaîne de `drawtext` sur une seule toile le rend.
//!
//! **Le graphe reste borné.** Un geste dure au plus 2 s
//! (`svarog_timeline::Animation`), [`MOST`] images au plus s'y écrivent,
//! et un morceau de la machine à écrire ne reçoit que celles qu'il
//! croise.

use std::collections::BTreeSet;
use std::ops::Range;

use svarog_timeline::{Animation, FrameRate, TextLayer, TimeRange};

use crate::domain::Error;

use super::motion::{Clock, Moving, scale_at, scales};
use super::typed::{Piece, micros, written};

/// Une microseconde par seconde, en entier large.
const MICROS: i128 = 1_000_000;

/// Le plus d'images qu'un geste écrit, chacune son nœud : 2 s, la plus
/// longue durée d'un geste, à 120 i/s. Au-delà, une image en représente
/// plusieurs, et le graphe reste borné quelle que soit la cadence.
const MOST: i64 = 240;

/// Ce qui pose les images d'un calque : ses instants, et la cadence.
pub(super) struct Timing<'a> {
    /// Ses instants écrits, ceux que lisent les gestes.
    pub(super) clock: &'a Clock,
    /// Ses instants à lui dans le flux rendu.
    pub(super) own: TimeRange,
    /// La cadence de la timeline.
    pub(super) rate: FrameRate,
}

/// Un nœud à poser : ce qu'il dessine, quand, et avec quels gestes.
pub(super) struct Draw {
    pub(super) piece: Piece,
    pub(super) moving: Moving,
}

/// Les nœuds de `layer`, morceau par morceau, faits de ses morceaux
/// `pieces` et de ses gestes `moving` : un par morceau si le corps ne
/// change pas, sinon un par image du geste que le morceau croise, plus
/// celui du corps posé.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si une borne ne s'écrit pas en microsecondes.
pub(super) fn draws(
    layer: &TextLayer,
    pieces: Vec<Piece>,
    moving: &Moving,
    timing: &Timing<'_>,
) -> Result<Vec<Vec<Draw>>, Error> {
    if moving.scale.is_none() {
        let still = |piece| {
            vec![Draw {
                piece,
                moving: moving.clone(),
            }]
        };
        return Ok(pieces.into_iter().map(still).collect());
    }
    let (ranks, stride) = ranks(layer, timing)?;
    let tiles: Vec<(i64, (i64, i64))> = ranks
        .into_iter()
        .map(|rank| (rank, tile(rank, stride, timing.rate)))
        .collect();
    let rest = outside(&tiles)?;
    let mut groups = Vec::new();
    for piece in pieces {
        let mut draws = Vec::new();
        for &(rank, window) in &tiles {
            if let Some(draw) = framed(layer, (&piece, moving), (rank, window), timing)? {
                draws.push(draw);
            }
        }
        let steady = Piece {
            enable: format!("{}{rest}", piece.enable),
            ..piece
        };
        let posed = Moving {
            scale: None,
            ..moving.clone()
        };
        draws.push(Draw {
            piece: steady,
            moving: posed,
        });
        groups.push(draws);
    }
    Ok(groups)
}

/// Le nœud de `piece` pour l'image `rank`, visible sur `window` ; aucun
/// si le morceau ne la croise pas.
fn framed(
    layer: &TextLayer,
    (piece, moving): (&Piece, &Moving),
    (rank, (from, to)): (i64, (i64, i64)),
    timing: &Timing<'_>,
) -> Result<Option<Draw>, Error> {
    let span = (from.max(piece.span.0), to.min(piece.span.1));
    if span.0 >= span.1 {
        return Ok(None);
    }
    let rate = timing.rate;
    let at = format!("({rank}*{}/{})", rate.den(), rate.num());
    let piece = Piece {
        text: piece.text.clone(),
        enable: format!(
            "{}*gte(t,{})*lt(t,{})",
            piece.enable,
            written(from)?,
            written(to)?
        ),
        span,
    };
    let moving = Moving {
        scale: scale_at(layer, timing.clock, &at),
        ..moving.clone()
    };
    Ok(Some(Draw { piece, moving }))
}

/// Les rangs des images où le corps de `layer` change, pris de `stride`
/// en `stride` : celles de son entrée et de sa sortie, quand leur geste
/// touche au corps.
fn ranks(layer: &TextLayer, timing: &Timing<'_>) -> Result<(BTreeSet<i64>, i64), Error> {
    let start = micros(timing.own.start())?;
    let end = micros(timing.own.end())?;
    let length = |side: Option<Animation>| {
        side.filter(|animation| scales(animation.kind))
            .map(|animation| micros(animation.duration()))
            .transpose()
    };
    let sides: Vec<Range<i64>> = [
        length(layer.motion.entrance)?.map(|length| (start, start + length)),
        length(layer.motion.exit)?.map(|length| (end - length, end)),
    ]
    .into_iter()
    .flatten()
    .map(|side| between(side, timing.rate))
    .collect();
    let widest = sides
        .iter()
        .map(|side| side.end.saturating_sub(side.start))
        .max()
        .unwrap_or(0);
    let stride = widest.saturating_add(MOST - 1).div_euclid(MOST).max(1);
    let mut ranks = BTreeSet::new();
    for side in sides {
        let first = side.start.div_euclid(stride) * stride;
        ranks.extend((first..side.end).step_by(usize::try_from(stride).unwrap_or(1)));
    }
    Ok((ranks, stride))
}

/// Les rangs des images dont l'instant tombe dans `[from, to)`
/// microsecondes.
fn between((from, to): (i64, i64), rate: FrameRate) -> Range<i64> {
    let first = |micros: i64| {
        let scaled = i128::from(micros) * i128::from(rate.num().get());
        let unit = i128::from(rate.den().get()) * MICROS;
        // Le plus petit rang dont l'instant atteint `micros`.
        saturated(-(-scaled).div_euclid(unit))
    };
    first(from)..first(to)
}

/// La fenêtre de l'image `rank` qui en représente `stride`, en
/// microsecondes : centrée sur son instant, d'une demi-largeur de chaque
/// côté.
fn tile(rank: i64, stride: i64, rate: FrameRate) -> (i64, i64) {
    let edge = |halves: i128| {
        let scaled = halves * i128::from(rate.den().get()) * MICROS;
        let unit = 2 * i128::from(rate.num().get());
        // À la microseconde la plus proche, comme `time.rs`.
        saturated((scaled + unit / 2).div_euclid(unit))
    };
    let (rank, stride) = (i128::from(rank), i128::from(stride));
    (edge(2 * rank - stride), edge(2 * rank + stride))
}

/// Le complément des fenêtres de `tiles`, en facteurs d'`enable` : une
/// suite d'images voisines n'en écrit qu'un.
fn outside(tiles: &[(i64, (i64, i64))]) -> Result<String, Error> {
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for &(_, (from, to)) in tiles {
        match runs.last_mut() {
            Some(run) if run.1 == from => run.1 = to,
            _ => runs.push((from, to)),
        }
    }
    runs.iter()
        .map(|&(from, to)| {
            Ok(format!(
                "*(lt(t,{})+gte(t,{}))",
                written(from)?,
                written(to)?
            ))
        })
        .collect()
}

/// `value` borné à `i64` : un rang ou une borne qui en sortirait vient
/// d'une timeline de plusieurs siècles à une cadence absurde, et n'a pas
/// d'image à poser.
fn saturated(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

#[cfg(test)]
mod tests;
