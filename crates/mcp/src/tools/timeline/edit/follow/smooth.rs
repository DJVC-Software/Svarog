//! Le lissage du cadrage : un filtre gaussien centré.
//!
//! **Sans dépassement** : chaque valeur lissée est une moyenne à poids
//! positifs de ses voisines, donc reste entre leur plus petite et leur
//! plus grande. Un sujet qui s'arrête net ne fait pas aller le cadre
//! au-delà puis revenir, comme le ferait un ressort ou un filtre à
//! rebond. **Sans retard** : la fenêtre est centrée, ce qu'un calcul fait
//! d'avance permet, et un mouvement à vitesse constante passe tel quel.
//! Aux bords du clip, la première et la dernière valeur se prolongent.

/// `values` lissées d'un écart type de `sigma` trames ; telles quelles
/// sous une demi-trame.
pub(super) fn gaussian(values: &[f64], sigma: f64) -> Vec<f64> {
    if sigma < 0.5 || values.is_empty() {
        return values.to_vec();
    }
    let radius = (3.0 * sigma).ceil();
    let weights: Vec<f64> = (0..=whole(radius))
        .map(|step| {
            let step = f64::from(step);
            (-step * step / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let last = values.len() - 1;
    (0..values.len())
        .map(|center| {
            let (mut sum, mut total) = (0.0, 0.0);
            for (step, weight) in weights.iter().enumerate() {
                let before = values[center.saturating_sub(step)];
                let after = values[(center + step).min(last)];
                let count = if step == 0 { 1.0 } else { 2.0 };
                sum += weight * if step == 0 { before } else { before + after };
                total += weight * count;
            }
            sum / total
        })
        .collect()
}

/// Un rayon entier ; le lissage est borné à 5 s, le rayon à quelques
/// milliers de trames.
fn whole(radius: f64) -> u32 {
    // Borné juste au-dessus : la conversion est exacte.
    #[expect(clippy::cast_possible_truncation, reason = "borné à 0..=100 000")]
    #[expect(clippy::cast_sign_loss, reason = "borné à 0..=100 000")]
    let whole = radius.clamp(0.0, 100_000.0) as u32;
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_smoothed_without_overshoot() {
        let step: Vec<f64> = (0..60).map(|i| if i < 30 { 0.0 } else { 100.0 }).collect();
        let smoothed = gaussian(&step, 4.0);
        assert!(smoothed.iter().all(|v| (0.0..=100.0).contains(v)));
        assert!(smoothed.windows(2).all(|pair| pair[1] >= pair[0] - 1e-9));
        assert!(
            smoothed[29] > 0.0 && smoothed[30] < 100.0,
            "la marche est adoucie"
        );
    }

    #[test]
    fn a_steady_motion_passes_unchanged_away_from_the_edges() {
        let ramp: Vec<f64> = (0..100).map(f64::from).collect();
        let smoothed = gaussian(&ramp, 3.0);
        assert!((20..80).all(|i| (smoothed[i] - ramp[i]).abs() < 1e-6));
    }

    #[test]
    fn a_jitter_is_damped() {
        let jitter: Vec<f64> = (0..80)
            .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let smoothed = gaussian(&jitter, 3.0);
        // Loin des bords, que la première et la dernière valeur prolongent.
        let inner = &smoothed[10..70];
        assert!(inner.iter().all(|v| v.abs() < 0.01), "{inner:?}");
    }
}
