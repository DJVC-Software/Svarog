//! Le spectre d'une fenêtre : une FFT radix 2 itérative, écrite ici plutôt
//! que tirée de `rustfft`. L'analyse du rythme n'en fait qu'une taille
//! (1 024 points) et ne lit que les modules ; trente lignes valent mieux
//! qu'une dépendance et ses générateurs SIMD pour cela (docs/INGENIERIE.md
//! § 4.4).

use std::f32::consts::PI;

/// Les modules des `n / 2 + 1` premières raies du spectre de `frame`, dont
/// la longueur est une puissance de deux.
#[expect(
    clippy::cast_precision_loss,
    reason = "des rangs de raie, bien en deçà de 2^24"
)]
pub(super) fn magnitudes(frame: &[f32]) -> Vec<f32> {
    let n = frame.len();
    let mut re: Vec<f32> = frame.to_vec();
    let mut im = vec![0.0_f32; n];
    reorder(&mut re);
    let mut size = 2;
    while size <= n {
        let step = -2.0 * PI / size as f32;
        for start in (0..n).step_by(size) {
            for k in 0..size / 2 {
                let (sin, cos) = (step * k as f32).sin_cos();
                let (a, b) = (start + k, start + k + size / 2);
                let tr = re[b] * cos - im[b] * sin;
                let ti = re[b] * sin + im[b] * cos;
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        size *= 2;
    }
    (0..=n / 2).map(|k| re[k].hypot(im[k])).collect()
}

/// L'ordre à bits inversés, que la FFT en place attend.
fn reorder(values: &mut [f32]) {
    let n = values.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            values.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::cast_precision_loss, reason = "des rangs de 64 points")]
    fn a_pure_tone_on_a_bin_has_all_its_energy_in_that_bin() {
        let n = 64;
        let frame: Vec<f32> = (0..n)
            .map(|i| (2.0 * PI * 5.0 * i as f32 / n as f32).cos())
            .collect();
        let spectrum = magnitudes(&frame);
        assert_eq!(spectrum.len(), 33);
        // Un cosinus d'amplitude 1 sur 64 points : 32 dans sa raie.
        assert!((spectrum[5] - 32.0).abs() < 1e-3, "{spectrum:?}");
        let elsewhere: f32 = spectrum
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != 5)
            .map(|(_, m)| m)
            .sum();
        assert!(elsewhere < 1e-3, "{spectrum:?}");
    }

    #[test]
    fn an_impulse_has_a_flat_spectrum() {
        let mut frame = vec![0.0; 16];
        frame[0] = 1.0;
        assert!(magnitudes(&frame).iter().all(|m| (m - 1.0).abs() < 1e-6));
    }
}
