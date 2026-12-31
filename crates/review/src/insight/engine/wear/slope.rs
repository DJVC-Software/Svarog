//! La preuve d'une usure : la pente de `ln(performance relative)` selon le
//! rang de répétition récente, son écart type tiré d'un bootstrap semé des
//! posts, et la p-valeur du test des rangs de Kendall, dont la loi sous
//! « pas de lien » est connue en forme fermée. Le même partage que pour
//! un écart (`evidence.rs`) : l'effet et ses intervalles du bootstrap, la
//! p-valeur des rangs, juste dans les queues.

use std::f64::consts::SQRT_2;

use super::super::evidence::{ROUNDS, Ratio, Z_MAX, Z80, Z95};
use super::super::ranks::erfc;
use super::super::stats::{SplitMix, as_f64};

/// Un post : son rang de répétition récente, et `ln` de sa performance
/// relative.
pub(super) type Point = (f64, f64);

/// L'effet d'une répétition de plus, `exp(pente)`, et sa preuve ; rien si
/// les rangs ne varient pas.
pub(super) fn evidence(points: &[Point], seed: u64) -> Option<Ratio> {
    let centre = slope(points)?;
    let mut rng = SplitMix(seed);
    let len = points.len() as u64;
    let mut drawn = Vec::with_capacity(ROUNDS);
    let mut picked = Vec::with_capacity(points.len());
    for _ in 0..ROUNDS {
        picked.clear();
        for _ in 0..points.len() {
            let pick = usize::try_from(rng.next() % len).ok();
            picked.extend(pick.and_then(|pick| points.get(pick)));
        }
        drawn.extend(slope(&picked));
    }
    let spread = deviation(&drawn)?;
    let z = if spread > 0.0 { centre / spread } else { 0.0 };
    let bound = |width: f64| (centre + width * spread).exp();
    Some(Ratio {
        effect: centre.exp(),
        low: bound(-Z95),
        high: bound(Z95),
        low80: bound(-Z80),
        high80: bound(Z80),
        z: z.clamp(-Z_MAX, Z_MAX),
        p: kendall(points),
    })
}

/// La pente des moindres carrés ; rien si les rangs sont tous égaux.
fn slope(points: &[Point]) -> Option<f64> {
    let count = as_f64(points.len());
    let mean_x = points.iter().map(|(x, _)| x).sum::<f64>() / count;
    let mean_y = points.iter().map(|(_, y)| y).sum::<f64>() / count;
    let (mut cross, mut square) = (0.0, 0.0);
    for (x, y) in points {
        cross += (x - mean_x) * (y - mean_y);
        square += (x - mean_x).powi(2);
    }
    (square > 0.0).then(|| cross / square)
}

fn deviation(values: &[f64]) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let count = as_f64(values.len());
    let mean = values.iter().sum::<f64>() / count;
    let square = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
    Some((square / (count - 1.0)).sqrt())
}

/// La p-valeur bilatérale du τ de Kendall : `S`, la somme des signes des
/// paires, contre sa variance corrigée des ex æquo, avec correction de
/// continuité ; 1 sans variance.
fn kendall(points: &[Point]) -> f64 {
    let mut sum = 0.0;
    for (rank, (x, y)) in points.iter().enumerate() {
        for (other_x, other_y) in &points[rank + 1..] {
            sum += sign(other_x - x) * sign(other_y - y);
        }
    }
    let n = as_f64(points.len());
    let xs = ties(points.iter().map(|(x, _)| *x));
    let ys = ties(points.iter().map(|(_, y)| *y));
    let term = |t: f64| t * (t - 1.0) * 2.0f64.mul_add(t, 5.0);
    let mut variance = (term(n)
        - xs.iter().copied().map(term).sum::<f64>()
        - ys.iter().copied().map(term).sum::<f64>())
        / 18.0;
    if n > 2.0 {
        let triple = |groups: &[f64]| {
            groups
                .iter()
                .map(|t| t * (t - 1.0) * (t - 2.0))
                .sum::<f64>()
        };
        variance += triple(&xs) * triple(&ys) / (9.0 * n * (n - 1.0) * (n - 2.0));
    }
    let pair = |groups: &[f64]| groups.iter().map(|t| t * (t - 1.0)).sum::<f64>();
    variance += pair(&xs) * pair(&ys) / (2.0 * n * (n - 1.0));
    if variance <= 0.0 {
        return 1.0;
    }
    let gap = (sum.abs() - 1.0).max(0.0);
    erfc(gap / variance.sqrt() / SQRT_2).min(1.0)
}

fn sign(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// La taille de chaque groupe d'ex æquo de `values` (plus d'une valeur).
fn ties(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut sorted: Vec<f64> = values.collect();
    sorted.sort_by(f64::total_cmp);
    sorted
        .chunk_by(|a, b| a.total_cmp(b).is_eq())
        .filter(|group| group.len() > 1)
        .map(|group| as_f64(group.len()))
        .collect()
}
