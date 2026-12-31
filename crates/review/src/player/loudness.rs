//! Le gain du master en lecture (SV-475) : la sonie intégrée du mix en
//! direct, mesurée ici comme `ebur128` la mesure à l'export, et l'écart à
//! la cible du master.
//!
//! **La même mesure, sur les mêmes échantillons.** Le mix en direct égale
//! l'export à −60 dB près (SV-469, `even.rs`) ; mesurée par la
//! pondération K et le double seuil de la recommandation UIT-R BS.1770,
//! sa sonie est celle que la passe de mesure de l'export lit
//! (`render/ffmpeg/master.rs`), et le gain qu'on en tire est le même.
//!
//! **Le limiteur ne joue pas en direct** : il ne retient que les crêtes,
//! et l'entendre demanderait un suréchantillonnage et une anticipation
//! dans la boucle du mix. Le gain s'entend ; une crête qui dépasse la
//! pleine échelle s'écrête au haut-parleur (`mix.rs`), là où l'export la
//! limite.

use super::mix::{Buffers, Mix};

/// Les échantillons d'un pas de mesure : 100 ms à 48 kHz.
const STEP: usize = 4_800;
/// Les pas d'un bloc de mesure : 400 ms, qui avancent de 100 ms.
const STEPS: usize = 4;
/// Le seuil absolu, en LUFS.
const ABSOLUTE: f64 = -70.0;
/// Le seuil relatif, sous la sonie des blocs retenus, en LU.
const RELATIVE: f64 = -10.0;
/// Le plus grand gain posé, en centièmes de dB, comme à l'export.
const MOST: i32 = 4_000;

/// Un filtre du second ordre, ses coefficients et son état.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    state: [f64; 2],
}

impl Biquad {
    /// L'échantillon `x` filtré (forme directe II transposée).
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.state[0];
        self.state[0] = self.b[1] * x - self.a[0] * y + self.state[1];
        self.state[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// La pondération K à 48 kHz : le plateau de la tête, puis le passe-haut
/// RLB, aux coefficients de la recommandation.
const fn k_weighting() -> [Biquad; 2] {
    let shelf = Biquad {
        b: [
            1.535_124_859_586_97,
            -2.691_696_189_406_38,
            1.198_392_810_852_85,
        ],
        a: [-1.690_659_293_182_41, 0.732_480_774_215_85],
        state: [0.0; 2],
    };
    let high_pass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [-1.990_047_454_833_98, 0.990_072_250_366_21],
        state: [0.0; 2],
    };
    [shelf, high_pass]
}

/// La sonie intégrée de `mix` sur ses `frames` premiers échantillons, en
/// LUFS ; `None` pour un silence.
pub(super) fn integrated(mix: &Mix, frames: usize) -> Option<f64> {
    let mut filters = [k_weighting(), k_weighting()];
    let mut buffers = Buffers::new(STEP);
    let mut steps = Vec::with_capacity(frames / STEP + 1);
    let mut first = 0;
    while first + STEP <= frames {
        let sum = mix.summed(i64::try_from(first).ok()?, STEP, &mut buffers);
        let mut energy = 0.0;
        for frame in sum.as_chunks::<2>().0 {
            for (channel, filter) in filters.iter_mut().enumerate() {
                let x = f64::from(frame[channel]);
                let weighted = filter.iter_mut().fold(x, |x, stage| stage.run(x));
                energy += weighted * weighted;
            }
        }
        steps.push(energy / real(STEP));
        first += STEP;
    }
    gated(&steps)
}

/// Un compte d'échantillons ou de blocs, en flottant : il tient dans les
/// 32 bits d'un `u32` pour toute durée d'épisode.
fn real(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::from(u32::MAX), f64::from)
}

/// La sonie intégrée des pas d'énergie `steps`, sous les deux seuils.
fn gated(steps: &[f64]) -> Option<f64> {
    let blocks: Vec<f64> = steps
        .windows(STEPS)
        .map(|window| window.iter().sum::<f64>() / real(STEPS))
        .collect();
    let loudness = |energy: f64| -0.691 + 10.0 * energy.log10();
    let mean =
        |kept: &[f64]| (!kept.is_empty()).then(|| kept.iter().sum::<f64>() / real(kept.len()));
    let heard: Vec<f64> = blocks
        .iter()
        .copied()
        .filter(|energy| loudness(*energy) > ABSOLUTE)
        .collect();
    let floor = loudness(mean(&heard)?) + RELATIVE;
    let kept: Vec<f64> = heard
        .into_iter()
        .filter(|energy| loudness(*energy) > floor)
        .collect();
    mean(&kept).map(loudness)
}

/// Le gain, en centièmes de dB, qui amène `mix` à `target` dixièmes de
/// LUFS ; nul pour un silence.
pub(super) fn gain(mix: &Mix, frames: usize, target: i32) -> i32 {
    let Some(measured) = integrated(mix, frames) else {
        return 0;
    };
    let wanted = (f64::from(target) / 10.0 - measured) * 100.0;
    // Borné à ±4 000 avant la conversion, qui n'a rien à tronquer.
    #[expect(clippy::cast_possible_truncation, reason = "borné")]
    let hundredths = wanted.round().clamp(f64::from(-MOST), f64::from(MOST)) as i32;
    hundredths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_scale_997_hertz_sine_in_both_channels_reads_zero_lufs() {
        let mut filters = [k_weighting(), k_weighting()];
        let mut steps = Vec::new();
        for step in 0..50 {
            let mut energy = 0.0;
            for at in 0..STEP {
                let t = real(step * STEP + at) / 48_000.0;
                let x = (2.0 * std::f64::consts::PI * 997.0 * t).sin();
                for filter in &mut filters {
                    let weighted = filter.iter_mut().fold(x, |x, stage| stage.run(x));
                    energy += weighted * weighted;
                }
            }
            steps.push(energy / real(STEP));
        }
        let read = gated(&steps).unwrap_or(f64::NAN);
        // BS.1770 : −3,01 LUFS par canal, deux canaux, soit 0.
        assert!(read.abs() < 0.1, "{read}");
    }

    #[test]
    fn silence_has_no_loudness() {
        assert_eq!(gated(&[0.0; 20]), None);
    }
}
