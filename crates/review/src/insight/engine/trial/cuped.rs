//! La performance d'un post corrigée par l'ordinaire de son compte
//! (CUPED, Deng et al. 2013), et le bruit qui reste (SV-462).
//!
//! `y = ln(vues à J+7)`, `x = ln(ordinaire du compte)`, la médiane des
//! vues à J+7 des 20 posts d'avant (§1 de `moteur.md`) : une covariable
//! connue avant la publication, que la variante ne peut pas changer.
//! Corrigé, `y − θ (x − x̄)`, `θ = cov(x, y) / var(x)`. Avec `θ = 1`, c'est
//! le logarithme de la performance relative ; `θ` estimé retire de
//! l'ordinaire ce qui en passe vraiment dans les vues, ni plus ni moins.
//! Il est estimé sur tous les posts ensemble, sans regarder leur
//! variante : la correction est la même pour chaque ordre que le test de
//! permutation essaie, qui reste exact.

use super::super::sample::Sample;
use super::super::stats::as_f64;

/// Les posts d'histoire qu'il faut au moins pour dire le bruit d'un
/// compte.
pub(crate) const HISTORY: usize = 10;

/// `(x, y)` d'un post qui a ses vues à J+7 et sa performance relative.
pub(crate) fn point(sample: &Sample) -> Option<(f64, f64)> {
    let (week, relative) = (sample.week?, sample.relative?);
    (week > 0.0 && relative > 0.0).then(|| ((week / relative).ln(), week.ln()))
}

/// La pente `θ` de `points`, bornée entre 0 et 2 ; 1 (la performance
/// relative) quand l'ordinaire ne varie presque pas.
pub(crate) fn theta(points: &[(f64, f64)]) -> f64 {
    let n = as_f64(points.len());
    if points.len() < 4 {
        return 1.0;
    }
    let (mx, my) = (
        points.iter().map(|p| p.0).sum::<f64>() / n,
        points.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx < 1e-6 * n {
        return 1.0;
    }
    (sxy / sxx).clamp(0.0, 2.0)
}

/// Les `y` de `points` corrigés par `theta`.
pub(crate) fn adjusted(points: &[(f64, f64)], theta: f64) -> Vec<f64> {
    let mx = points.iter().map(|p| p.0).sum::<f64>() / as_f64(points.len().max(1));
    points.iter().map(|p| p.1 - theta * (p.0 - mx)).collect()
}

/// Le bruit d'un compte : l'écart type des résidus de ses posts
/// d'histoire, corrigés comme le seront ceux de l'essai.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Noise {
    pub sigma: f64,
    pub posts: usize,
}

/// Le bruit du compte `account`, mesuré sur ses posts publiés avant
/// `before` ; rien avec moins de [`HISTORY`] posts comparables.
pub(crate) fn noise(samples: &[Sample], account: &str, before: i64) -> Option<Noise> {
    let points: Vec<(f64, f64)> = samples
        .iter()
        .filter(|s| s.account == account && s.at < before)
        .filter_map(point)
        .collect();
    if points.len() < HISTORY {
        return None;
    }
    let values = adjusted(&points, theta(&points));
    let mean = values.iter().sum::<f64>() / as_f64(values.len());
    // Deux degrés de liberté pris : la moyenne et la pente.
    let square: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    let sigma = (square / as_f64(values.len() - 2)).sqrt();
    (sigma > 0.0).then_some(Noise {
        sigma,
        posts: points.len(),
    })
}
