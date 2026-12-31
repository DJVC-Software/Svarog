//! La détection bayésienne en ligne des ruptures (Adams et `MacKay` 2007,
//! <https://arxiv.org/abs/0710.3742>) : après chaque post, la loi de la
//! « longueur de série », le nombre de posts depuis la dernière rupture.
//!
//! Chaque série a une moyenne et une variance inconnues, sous un a priori
//! conjugué Normale-Gamma : la prédiction du post suivant est une loi de
//! Student, et la récursion est exacte. Le hasard est constant : une
//! rupture tous les 100 posts a priori, trois à six mois de publication.
//! La recommandation 9 de `docs/analyse/recherche-moteur-2026.md` disait 1
//! sur 40 et une alerte sur les 5 derniers posts ; mesuré sur des séries
//! simulées (`docs/analyse/moteur.md`, §9.1), 1 sur 40 donne une fausse
//! alerte dans 12 séries sans rupture sur 100, 1 sur 100 dans 3, pour la
//! même rupture franche retrouvée ; et une fenêtre de 5 posts ne retrouve
//! qu'un tiers des ruptures d'un écart type et demi, celle de 10 posts six
//! sur dix.

use super::super::stats::as_f64;

/// Une rupture tous les 100 posts, a priori.
const HAZARD: f64 = 1.0 / 100.0;
/// « Récente » : dans les 10 derniers posts.
pub(super) const RECENT: usize = 10;

/// L'a priori Normale-Gamma d'une série : la moyenne `mean`, vue comme
/// `kappa` posts ; la précision de loi Gamma(`alpha`, `beta`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Prior {
    pub mean: f64,
    pub kappa: f64,
    pub alpha: f64,
    pub beta: f64,
}

/// Ce que la série dit après un post : la probabilité d'une rupture dans
/// les [`RECENT`] derniers posts, et le premier post de la série la plus
/// probable parmi elles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Step {
    pub recent: f64,
    pub start: usize,
}

/// Les statistiques suffisantes d'une série en cours.
#[derive(Clone, Copy, Debug)]
struct Run {
    mean: f64,
    kappa: f64,
    alpha: f64,
    beta: f64,
}

impl Run {
    const fn new(prior: Prior) -> Self {
        Self {
            mean: prior.mean,
            kappa: prior.kappa,
            alpha: prior.alpha,
            beta: prior.beta,
        }
    }

    /// Le log de la densité prédictive de `x` : une Student à `2α` degrés,
    /// centrée sur la moyenne, d'échelle² `β (κ + 1) / (α κ)`.
    fn predict(&self, x: f64) -> f64 {
        let nu = 2.0 * self.alpha;
        let scale = self.beta * (self.kappa + 1.0) / (self.alpha * self.kappa);
        let gap = (x - self.mean).powi(2) / (nu * scale);
        ln_gamma(f64::midpoint(nu, 1.0))
            - ln_gamma(nu / 2.0)
            - 0.5 * (nu * std::f64::consts::PI * scale).ln()
            - f64::midpoint(nu, 1.0) * gap.ln_1p()
    }

    /// La série après le post `x`.
    fn grow(&self, x: f64) -> Self {
        let kappa = self.kappa + 1.0;
        Self {
            mean: self.kappa.mul_add(self.mean, x) / kappa,
            kappa,
            alpha: self.alpha + 0.5,
            beta: self.beta + self.kappa * (x - self.mean).powi(2) / (2.0 * kappa),
        }
    }
}

/// Après chaque valeur de `series`, la probabilité d'une rupture récente.
/// Une série qui part du premier post n'est pas une rupture.
pub(super) fn steps(series: &[f64], prior: Prior) -> Vec<Step> {
    // (log-poids, série) ; la longueur d'une série est son rang + 1, la
    // plus récente en tête.
    let mut runs: Vec<(f64, Run)> = Vec::new();
    let mut found = Vec::with_capacity(series.len());
    let (grow, cut) = ((1.0 - HAZARD).ln(), HAZARD.ln());
    for (index, x) in series.iter().copied().enumerate() {
        let fresh = Run::new(prior);
        let mut next: Vec<(f64, Run)> = Vec::with_capacity(runs.len() + 1);
        if runs.is_empty() {
            next.push((0.0, fresh.grow(x)));
        } else {
            let weights: Vec<f64> = runs.iter().map(|(w, run)| w + run.predict(x)).collect();
            // Une nouvelle série commence à ce post : il est jugé sur l'a
            // priori, les séries en cours sur leur passé. Les poids sont
            // normalisés, leur somme vaut 1 (log 0).
            next.push((cut + fresh.predict(x), fresh.grow(x)));
            next.extend(
                runs.iter()
                    .zip(&weights)
                    .map(|((_, run), weight)| (weight + grow, run.grow(x))),
            );
        }
        let total = log_sum(&next.iter().map(|(w, _)| *w).collect::<Vec<_>>());
        for (weight, _) in &mut next {
            *weight -= total;
        }
        found.push(step(&next, index));
        runs = next;
    }
    found
}

/// La probabilité d'une rupture dans les derniers posts, après le post
/// `index`, et le début de la série la plus probable parmi elles.
fn step(runs: &[(f64, Run)], index: usize) -> Step {
    // Une série de longueur `index + 1` part du premier post.
    let recent = runs.iter().take(RECENT.min(index)).map(|(w, _)| w.exp());
    let (mut total, mut best, mut length) = (0.0, f64::NEG_INFINITY, 1);
    for (rank, weight) in recent.enumerate() {
        total += weight;
        if weight > best {
            (best, length) = (weight, rank + 1);
        }
    }
    Step {
        recent: total,
        start: (index + 1).saturating_sub(length),
    }
}

/// `ln Σ exp(values)`, sans débordement.
fn log_sum(values: &[f64]) -> f64 {
    let top = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if top == f64::NEG_INFINITY {
        return top;
    }
    top + values.iter().map(|v| (v - top).exp()).sum::<f64>().ln()
}

/// `ln Γ(x)` pour `x > 0` (Lanczos, g = 7, neuf termes) : précis à 1e-13.
fn ln_gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let x = x - 1.0;
    let sum = C
        .iter()
        .enumerate()
        .skip(1)
        .fold(C[0], |sum, (rank, c)| sum + c / (x + as_f64(rank)));
    let t = x + G + 0.5;
    0.5 * std::f64::consts::TAU.ln() + (x + 0.5) * t.ln() - t + sum.ln()
}
