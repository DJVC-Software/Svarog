//! Le pourcentage vu relatif à la durée (SV-460, recommandation 6 de
//! `recherche-moteur-2026.md`).
//!
//! **Peu de posts** : un post se rapporte à la médiane des autres posts de
//! son compte dans sa tranche de durée (`engine/bands.rs`, la table des
//! posts et du brouillon), s'ils sont au moins trois.
//!
//! **Dès [`CURVE`] posts** sur au moins deux tranches de trois posts : une
//! courbe `logit(% vu) = a + b · ln(durée)`, ajustée par Theil-Sen (la
//! médiane des pentes de toutes les paires, Sen 1968) puis `a` la médiane
//! des `logit − b · ln(durée)`. Simple : deux nombres. Robuste : un post
//! viral ou une boucle ne la déplace pas, la médiane résiste à près de
//! 30 % de points aberrants. Monotone : une droite, et une pente positive
//! (plus long, plus vu) est ramenée à zéro, aucun compte n'ayant de
//! raison mécanique de mieux retenir ses vidéos longues. Le logit garde
//! l'attendu entre 0 et 100 % ; le % vu est borné à 1–99 % pour le calcul,
//! une boucle propre (plus de 100 %) gardant son rapport entier à
//! l'attendu.

use std::collections::BTreeMap;

use super::super::bands::{DURATIONS, band};
use super::super::relative::FLOOR;
use super::super::sample::Sample;
use super::super::stats::median;
use super::Basis;

/// Les posts d'un compte à partir desquels la courbe remplace les
/// tranches : assez pour que la médiane des pentes ne tienne pas à
/// quelques paires.
pub(crate) const CURVE: usize = 20;
/// Les bornes du % vu pour le logit, en part.
const EDGE: f64 = 0.01;

/// Un post qui a son % vu et sa durée : son rang, `ln(durée)` et le % vu.
#[derive(Clone, Copy)]
struct Point {
    rank: usize,
    x: f64,
    percent: f64,
}

/// Pose le % vu relatif de chaque post de `samples` qui a son % vu et sa
/// durée, compte par compte.
pub(super) fn relate(samples: &mut [Sample]) {
    let mut accounts: BTreeMap<(&str, &str), Vec<Point>> = BTreeMap::new();
    for (rank, sample) in samples.iter().enumerate() {
        let (Some(percent), Some(length)) = (sample.seen.percent, sample.seen.length) else {
            continue;
        };
        if percent > 0.0 && length > 0.0 {
            let key = (sample.account.as_str(), sample.network.as_str());
            let point = Point {
                rank,
                x: length.ln(),
                percent,
            };
            accounts.entry(key).or_default().push(point);
        }
    }
    let posed: Vec<(usize, f64, Basis)> = accounts
        .into_values()
        .flat_map(|points| match fit(&points) {
            Some(line) => curved(&points, line),
            None => banded(&points),
        })
        .collect();
    for (rank, relative, basis) in posed {
        if let Some(sample) = samples.get_mut(rank) {
            sample.seen.relative = Some(relative);
            sample.seen.basis = Some(basis);
        }
    }
}

/// La courbe d'un compte, `(a, b)` ; rien sous [`CURVE`] posts ou sans
/// deux tranches de durée d'au moins trois posts.
fn fit(points: &[Point]) -> Option<(f64, f64)> {
    if points.len() < CURVE {
        return None;
    }
    let mut tranches: BTreeMap<&str, usize> = BTreeMap::new();
    for point in points {
        *tranches.entry(band(&DURATIONS, point.x.exp())).or_default() += 1;
    }
    if tranches.values().filter(|count| **count >= FLOOR).count() < 2 {
        return None;
    }
    let y: Vec<f64> = points.iter().map(|point| logit(point.percent)).collect();
    let mut slopes = Vec::new();
    for (i, a) in points.iter().enumerate() {
        for (j, b) in points.iter().enumerate().skip(i + 1) {
            let run = b.x - a.x;
            if run.abs() > 1e-9 {
                slopes.push((y[j] - y[i]) / run);
            }
        }
    }
    let slope = median(&slopes)?.min(0.0);
    let rests: Vec<f64> = points
        .iter()
        .zip(&y)
        .map(|(point, y)| y - slope * point.x)
        .collect();
    Some((median(&rests)?, slope))
}

/// Chaque post face à la courbe `line` de son compte.
fn curved(points: &[Point], line: (f64, f64)) -> Vec<(usize, f64, Basis)> {
    let (a, b) = line;
    points
        .iter()
        .map(|point| {
            let expected = 100.0 / (1.0 + (-(a + b * point.x)).exp());
            (point.rank, point.percent / expected, Basis::Curve)
        })
        .collect()
}

/// Chaque post face à la médiane des autres posts de sa tranche, s'ils
/// sont au moins [`FLOOR`].
fn banded(points: &[Point]) -> Vec<(usize, f64, Basis)> {
    let tranche = |point: &Point| band(&DURATIONS, point.x.exp());
    points
        .iter()
        .filter_map(|point| {
            let others: Vec<f64> = points
                .iter()
                .filter(|other| other.rank != point.rank && tranche(other) == tranche(point))
                .map(|other| other.percent)
                .collect();
            if others.len() < FLOOR {
                return None;
            }
            let usual = median(&others).filter(|usual| *usual > 0.0)?;
            Some((point.rank, point.percent / usual, Basis::Band))
        })
        .collect()
}

/// `ln(p / (1 − p))` du pourcentage `percent`, borné à 1–99 %.
fn logit(percent: f64) -> f64 {
    let share = (percent / 100.0).clamp(EDGE, 1.0 - EDGE);
    (share / (1.0 - share)).ln()
}
