//! La preuve d'un excès de départ (SV-464), post par post : chaque post
//! donne un écart en log, ses départs après un geste face à ses propres
//! secondes sans geste. L'effet est la médiane de ces écarts ; ses
//! intervalles et `P(effet > 1)` viennent d'un bootstrap semé, comme ceux
//! d'un écart (`evidence.rs`), et sa p-valeur du **test des signes** :
//! sous « pas d'effet », un écart est aussi souvent positif que négatif.
//! Comme le test des rangs des constats, il ne tire rien et ne suppose
//! aucune loi.

use super::super::evidence::{ROUNDS, Ratio, Z_MAX, Z80, Z95};
use super::super::stats::{SplitMix, as_f64, median, middle, resample};

/// L'effet de `gaps`, des écarts en log, et sa preuve, par bootstrap semé
/// par `seed` ; rien sans deux écarts.
pub(super) fn ratio(gaps: &[f64], seed: u64) -> Option<Ratio> {
    if gaps.len() < 2 {
        return None;
    }
    let centre = median(gaps)?;
    let mut rng = SplitMix(seed);
    let mut drawn = Vec::new();
    let medians: Vec<f64> = (0..ROUNDS)
        .filter_map(|_| {
            resample(gaps, &mut rng, &mut drawn);
            middle(&mut drawn)
        })
        .collect();
    let spread = deviation(&medians)?;
    let z = if spread > 0.0 {
        centre / spread
    } else {
        Z_MAX * centre.signum()
    };
    let bound = |width: f64| (centre + width * spread).exp();
    Some(Ratio {
        effect: centre.exp(),
        low: bound(-Z95),
        high: bound(Z95),
        low80: bound(-Z80),
        high80: bound(Z80),
        z: z.clamp(-Z_MAX, Z_MAX),
        p: sign_test(gaps),
    })
}

/// La p-valeur bilatérale de « la médiane des écarts `gaps` est nulle » :
/// le test des signes, exact, les écarts nuls écartés. Il ne suppose pas
/// les écarts symétriques, ce que le test des rangs signés supposerait :
/// un post qui n'a qu'un geste d'un genre donne un écart d'une seule
/// seconde, dont la loi est penchée (mesuré sur des courbes sans effet,
/// quand la courbe s'interpolait encore : les rangs signés retenaient des
/// musiques « solides » dans 2 tirages sur 40, les signes dans aucun).
pub(super) fn sign_test(gaps: &[f64]) -> f64 {
    let above = gaps.iter().filter(|gap| **gap > 0.0).count();
    let below = gaps.iter().filter(|gap| **gap < 0.0).count();
    let n = above + below;
    if n == 0 {
        return 1.0;
    }
    // ln C(n, i), de proche en proche ; la queue du côté le plus rare.
    let (fewer, total) = (above.min(below), as_f64(n));
    let mut chosen = 0.0_f64;
    let mut tail = 0.0;
    for i in 0..=fewer {
        tail += (chosen - total * std::f64::consts::LN_2).exp();
        chosen += (total - as_f64(i)).ln() - (as_f64(i) + 1.0).ln();
    }
    (2.0 * tail).min(1.0)
}

/// L'écart type de `values` ; rien s'il y en a moins de deux.
fn deviation(values: &[f64]) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let count = as_f64(values.len());
    let mean = values.iter().sum::<f64>() / count;
    let square = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
    Some((square / (count - 1.0)).sqrt())
}
