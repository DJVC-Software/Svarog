//! Le produit scalaire des boucles intérieures du modèle (SV-458).

/// Le produit scalaire de deux tranches de même longueur, sur huit
/// sommes partielles : sans elles, l'ordre des additions de flottants
/// interdit au compilateur de vectoriser.
pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    let len = a.len().min(b.len());
    let whole = len - len % LANES;
    let mut sums = [0.0; LANES];
    let (left, right) = (
        a[..whole].as_chunks::<LANES>().0,
        b[..whole].as_chunks::<LANES>().0,
    );
    for (x, y) in left.iter().zip(right) {
        for lane in 0..LANES {
            sums[lane] += x[lane] * y[lane];
        }
    }
    let tail: f64 = a[whole..len]
        .iter()
        .zip(&b[whole..len])
        .map(|(x, y)| x * y)
        .sum();
    sums.iter().sum::<f64>() + tail
}

/// Les sommes partielles : deux registres de quatre.
const LANES: usize = 8;
