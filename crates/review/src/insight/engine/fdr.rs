//! Le contrôle des fausses découvertes (SV-457) : Benjamini-Hochberg
//! (1995) à q = 0,10 sur **tous** les écarts que l'analyse a testés,
//! facteurs, niveaux et découpages ensemble. Parmi les écarts retenus, on
//! s'attend à au plus un sur dix sorti par hasard.
//!
//! Un écart peut dépendre de parents : il n'est testé que si l'un d'eux est
//! retenu (le découpage réseau × niche après le réseau ou la niche seuls,
//! à la manière de Yekutieli 2008), et ne reste retenu que si l'un d'eux
//! l'est encore une fois tous les tests posés. Les tests à venir (modèle,
//! ruptures, essais, rétention) s'inscrivent dans le même registre.

/// La part de fausses découvertes tolérée parmi les écarts retenus.
pub(crate) const FDR: f64 = 0.10;

/// Les écarts testés, dans l'ordre où ils l'ont été.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ledger {
    tests: Vec<Tested>,
}

#[derive(Clone, Debug)]
struct Tested {
    p: f64,
    /// Des tests inscrits avant celui-ci.
    parents: Vec<usize>,
}

impl Ledger {
    /// Inscrit un test de p-valeur `p` et rend sa place ; `parents` sont des
    /// places déjà rendues.
    pub(crate) fn test(&mut self, p: f64, parents: Vec<usize>) -> usize {
        self.tests.push(Tested { p, parents });
        self.tests.len() - 1
    }

    /// Le nombre de tests inscrits.
    pub(crate) fn len(&self) -> usize {
        self.tests.len()
    }

    /// Pour chaque test, vrai s'il est retenu : Benjamini-Hochberg sur tous,
    /// puis un test à parents seulement si l'un d'eux est retenu.
    pub(crate) fn verdicts(&self) -> Vec<bool> {
        let p: Vec<f64> = self.tests.iter().map(|tested| tested.p).collect();
        let mut kept = bh(&p, FDR);
        // Les parents sont inscrits avant leurs enfants : un passage suffit.
        for (rank, tested) in self.tests.iter().enumerate() {
            let orphan = !tested.parents.is_empty()
                && !tested
                    .parents
                    .iter()
                    .any(|parent| kept.get(*parent).copied().unwrap_or(false));
            if orphan && let Some(verdict) = kept.get_mut(rank) {
                *verdict = false;
            }
        }
        kept
    }
}

/// Benjamini-Hochberg : rangées par p croissante, les `k` premières sont
/// retenues, `k` le plus grand rang tel que `p₍ₖ₎ ≤ k q / m`.
pub(crate) fn bh(p: &[f64], q: f64) -> Vec<bool> {
    let mut order: Vec<usize> = (0..p.len()).collect();
    // À p égale, l'ordre d'inscription : le verdict ne dépend que des tests.
    order.sort_by(|a, b| p[*a].total_cmp(&p[*b]).then(a.cmp(b)));
    let tested = super::stats::as_f64(p.len());
    let cut = order
        .iter()
        .enumerate()
        .rev()
        .find(|(rank, test)| p[**test] <= super::stats::as_f64(rank + 1) * q / tested)
        .map_or(0, |(rank, _)| rank + 1);
    let mut kept = vec![false; p.len()];
    for test in order.iter().take(cut) {
        kept[*test] = true;
    }
    kept
}
