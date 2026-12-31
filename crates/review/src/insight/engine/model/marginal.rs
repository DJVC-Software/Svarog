//! Le `τ` d'un niveau de la mise en commun, quand il s'estime (SV-458) :
//! le mode a posteriori de la vraisemblance marginale du ridge fois l'a
//! priori demi-normal d'échelle 0,3.
//!
//! Avec `β ~ N(0, σ² Λ⁻¹)`, `y ~ N(0, σ² (I + X Λ⁻¹ Xᵀ))`, et à `σ²`
//! fixé, à une constante près :
//!
//! `ln p(y | τ) = −½ [ ln det A − ln det Λ + (yᵀy − yᵀXβ) / σ² ]`
//!
//! (lemme du déterminant et identité de Woodbury). Tout s'y lit dans un
//! balayage ([`super::state::Problem::scan`]) : `ln det A` et `yᵀXβ` pour
//! chaque `τ`, sans refactoriser.

use std::collections::BTreeMap;

use super::design::{Class, Tier};
use super::state::{Problem, Step};
use super::tune::{PRIOR, diagonal, step};
use crate::insight::engine::stats::as_f64;

/// Le `τ` de `taus` (du plus large au plus serré) qui maximise la
/// vraisemblance marginale fois l'a priori, pour le niveau `tier` et la
/// variance du bruit `noise` ; rien si l'ajustement de départ ne se
/// calcule pas.
pub(crate) fn mode(
    problem: &Problem<'_>,
    penalties: &BTreeMap<Class, f64>,
    (tier, noise): (Tier, f64),
    taus: &[f64],
) -> Option<f64> {
    let design = problem.design;
    let class = Class::Pool(tier);
    let lambda = |tau: f64| noise / (tau * tau);
    let widest = *taus.first()?;
    let mut base = penalties.clone();
    base.insert(class, lambda(widest));
    let state = problem.state(&diagonal(design, &base))?;
    let step = Step {
        leverage: false,
        ..step(design, class)
    };
    let k = as_f64(step.columns.len());
    let amounts: Vec<f64> = taus.iter().map(|t| lambda(*t) - lambda(widest)).collect();
    let total: f64 = design.y.iter().map(|y| y * y).sum();
    let mut best: Option<(f64, f64)> = None;
    for (tau, score) in taus.iter().zip(problem.scan(&state, &step, &amounts)) {
        let Some(score) = score else {
            continue;
        };
        let likelihood =
            -0.5 * (score.log_det - k * lambda(*tau).ln() + (total - score.explained) / noise);
        let prior = -tau * tau / (2.0 * PRIOR * PRIOR);
        let value = likelihood + prior;
        if best.is_none_or(|(kept, _)| value > kept) {
            best = Some((value, *tau));
        }
    }
    best.map(|(_, tau)| tau)
}
