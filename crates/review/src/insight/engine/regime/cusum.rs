//! Le contrôle des ruptures : un CUSUM bilatéral (Page 1954,
//! <https://doi.org/10.1093/biomet/41.1-2.100>) sur les écarts réduits à
//! la moyenne du régime en cours, marge `k = 0,5`, seuil `h = 5`. Une
//! rupture que BOCPD repère n'est retenue que si le CUSUM la voit aussi :
//! deux méthodes de principes différents, qui se trompent rarement
//! ensemble.

/// La marge, en écarts types : un écart plus petit ne s'accumule pas.
const MARGIN: f64 = 0.5;
/// Le seuil de l'alerte, en écarts types cumulés.
const LIMIT: f64 = 5.0;
/// Les posts du régime qu'il faut avant de juger le suivant.
const WARM: usize = 5;

/// Les débuts des régimes que le CUSUM repère dans `series`, d'écart type
/// `scale` : à chaque alerte, le dernier post où la somme était nulle,
/// d'où la dérive est partie.
pub(super) fn changes(series: &[f64], scale: f64) -> Vec<usize> {
    let mut found = Vec::new();
    if scale <= 0.0 {
        return found;
    }
    let (mut start, mut sums, mut zeros) = (0, (0.0_f64, 0.0_f64), (WARM, WARM));
    for (index, x) in series.iter().copied().enumerate() {
        if index.saturating_sub(start) < WARM {
            continue;
        }
        let regime = &series[start..index];
        let mean = regime.iter().sum::<f64>() / super::super::stats::as_f64(regime.len());
        let z = (x - mean) / scale;
        sums.0 = (sums.0 + z - MARGIN).max(0.0);
        sums.1 = (sums.1 - z - MARGIN).max(0.0);
        if sums.0 == 0.0 {
            zeros.0 = index + 1;
        }
        if sums.1 == 0.0 {
            zeros.1 = index + 1;
        }
        let alarm = match (sums.0 > LIMIT, sums.1 > LIMIT) {
            (true, _) => Some(zeros.0),
            (_, true) => Some(zeros.1),
            _ => None,
        };
        if let Some(change) = alarm {
            found.push(change);
            start = change;
            sums = (0.0, 0.0);
            zeros = (index + 1, index + 1);
        }
    }
    found
}
