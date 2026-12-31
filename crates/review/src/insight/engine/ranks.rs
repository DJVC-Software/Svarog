//! La p-valeur d'un écart (SV-457) : le test de permutation des rangs
//! (Mann-Whitney), dont la loi sous « pas d'effet » est connue en forme
//! fermée. Il ne tire rien, il est juste dans les queues, là où
//! Benjamini-Hochberg décide sur des centaines d'écarts, et il ne suppose
//! aucune loi des vues : seuls comptent les rangs des posts.

use std::f64::consts::SQRT_2;

use super::stats::as_f64;

/// La p-valeur bilatérale de « les posts de `with` ne font ni plus ni
/// moins que ceux de `without` » ; 1 si un côté est vide.
pub(crate) fn rank_test(with: &[f64], without: &[f64]) -> f64 {
    let (n1, n2) = (as_f64(with.len()), as_f64(without.len()));
    if with.is_empty() || without.is_empty() {
        return 1.0;
    }
    let (sum, ties) = rank_sum(with, without);
    let n = n1 + n2;
    let u = sum - n1 * (n1 + 1.0) / 2.0;
    let variance = n1 * n2 / 12.0 * ((n + 1.0) - ties / (n * (n - 1.0)));
    if variance <= 0.0 {
        return 1.0;
    }
    // La correction de continuité garde le test prudent sur peu de posts.
    let gap = ((u - n1 * n2 / 2.0).abs() - 0.5).max(0.0);
    erfc(gap / variance.sqrt() / SQRT_2).min(1.0)
}

/// La somme des rangs de `with` parmi tous les posts, et le terme des ex
/// æquo (Σ t³ − t) qui corrige la variance.
fn rank_sum(with: &[f64], without: &[f64]) -> (f64, f64) {
    let mut pooled: Vec<(f64, bool)> = with
        .iter()
        .map(|v| (*v, true))
        .chain(without.iter().map(|v| (*v, false)))
        .collect();
    pooled.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut sum, mut ties, mut start) = (0.0, 0.0, 0);
    while start < pooled.len() {
        let end = pooled[start..]
            .iter()
            .position(|(v, _)| v.total_cmp(&pooled[start].0).is_ne())
            .map_or(pooled.len(), |run| start + run);
        // Les ex æquo prennent le rang moyen de leur groupe.
        let rank = as_f64(start + end + 1) / 2.0;
        let inside = pooled[start..end].iter().filter(|(_, mine)| *mine).count();
        sum += rank * as_f64(inside);
        let size = as_f64(end - start);
        ties += size.powi(3) - size;
        start = end;
    }
    (sum, ties)
}

/// La fonction d'erreur complémentaire (Numerical Recipes, `erfcc`) :
/// erreur relative sous 1,2 × 10⁻⁷ partout, queues comprises.
pub(crate) fn erfc(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.5 * x.abs());
    let poly = [
        -1.265_512_23,
        1.000_023_68,
        0.374_091_96,
        0.096_784_18,
        -0.186_288_06,
        0.278_868_07,
        -1.135_203_98,
        1.488_515_87,
        -0.822_152_23,
        0.170_872_77,
    ]
    .iter()
    .rev()
    .fold(0.0, |sum, c| sum * t + c);
    let value = t * (-x * x + poly).exp();
    if x >= 0.0 { value } else { 2.0 - value }
}
