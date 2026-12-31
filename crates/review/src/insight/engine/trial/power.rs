//! Le calculateur d'un essai (SV-462) : pour un écart visé, les posts
//! qu'il faut par variante, d'après le bruit mesuré du compte, jamais
//! une constante.
//!
//! La formule est celle de deux moyennes comparées par un test bilatéral :
//! `n = 2 (t₁₋α/₂ + t₁₋β)² σ² / δ²`, `δ = ln(écart visé)`, `σ` l'écart type
//! des résidus du compte en log, `t` les quantiles de Student à `k − 1`
//! degrés de liberté, `k = 2n / taille d'un bloc` : l'ordre est tiré bloc
//! par bloc, ce sont les blocs que le test de permutation retourne, et ils
//! sont moins nombreux que les posts. Avec les quantiles normaux (1,96 et
//! 0,84), un essai ABBA de 24 posts par variante ne voyait l'écart visé
//! que 7 fois sur 10 au lieu de 8 (mesuré, `insight/tests/trial.rs`).
//! `n` se cherche par point fixe, de la formule normale vers celle de
//! Student. α = 5 % (bilatéral), puissance 80 %.

use super::super::evidence::Z95;
use super::super::stats::as_f64;
use super::Kind;

/// Le risque de conclure à tort, bilatéral.
pub(crate) const ALPHA: f64 = 0.05;
/// Les chances de voir l'écart visé, s'il est là : la cible de
/// [`Z_POWER`], que l'épreuve mesure.
#[cfg(test)]
pub(crate) const POWER: f64 = 0.80;
/// Le quantile normal de la puissance, `Φ⁻¹(0,80)`.
const Z_POWER: f64 = 0.841_621_233_573;
/// Les posts par variante, au moins : avec moins de six blocs ABBA (64
/// ordres possibles), la p-valeur de permutation ne peut pas descendre
/// sous 5 %.
pub(crate) const FLOOR: usize = 12;

/// Les posts qu'il faut par variante pour voir `target` (×1,3 : 1,3) sur
/// un compte de bruit `noise`, publiés selon `kind` ; un nombre pair,
/// jamais moins de [`FLOOR`]. Rien sans bruit mesuré ni écart.
pub(crate) fn per_arm(noise: f64, target: f64, kind: Kind) -> Option<usize> {
    let delta = target.ln().abs();
    if !(noise > 0.0 && delta > 0.0) {
        return None;
    }
    let ratio = (noise / delta).powi(2);
    let mut n = rounded(2.0 * (Z95 + Z_POWER).powi(2) * ratio);
    for _ in 0..20 {
        let freedom = as_f64((2 * n / kind.size()).max(2) - 1);
        let next =
            rounded(2.0 * (student(Z95, freedom) + student(Z_POWER, freedom)).powi(2) * ratio);
        if next == n {
            break;
        }
        n = next;
    }
    Some(n)
}

/// Le plus petit écart qu'un essai de `per_arm` posts par variante, publiés
/// selon `kind`, voit huit fois sur dix sur un compte de bruit `noise` :
/// « avec 10 posts de chaque côté, tu ne verras qu'un écart d'au moins
/// ×1,9 ».
pub(crate) fn detectable(noise: f64, per_arm: usize, kind: Kind) -> f64 {
    let n = per_arm.max(1);
    let freedom = as_f64((2 * n / kind.size()).max(2) - 1);
    let quantiles = student(Z95, freedom) + student(Z_POWER, freedom);
    (quantiles * noise * (2.0 / as_f64(n)).sqrt()).exp()
}

/// `raw` posts arrondis au nombre pair supérieur, bornés.
fn rounded(raw: f64) -> usize {
    // Borné : un écart minuscule ne demande pas des milliards de posts.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "raw est positif et borné"
    )]
    let raw = raw.ceil().clamp(0.0, 1e6) as usize;
    raw.max(FLOOR).div_ceil(2) * 2
}

/// Le quantile de Student à `freedom` degrés de liberté qui répond au
/// quantile normal `z` (développement de Cornish-Fisher, Abramowitz et
/// Stegun 26.7.5) : à 1 % près dès 3 degrés de liberté.
fn student(z: f64, freedom: f64) -> f64 {
    let (z2, v) = (z * z, freedom.max(1.0));
    let g1 = (z2 + 1.0) * z / 4.0;
    let g2 = ((5.0 * z2 + 16.0) * z2 + 3.0) * z / 96.0;
    let g3 = (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) * z / 384.0;
    z + g1 / v + g2 / (v * v) + g3 / (v * v * v)
}
