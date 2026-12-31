//! L'étirement, sur des sons de synthèse lus par rang : la hauteur, le
//! calage sur l'horloge, et son coût.

use std::time::Instant;

use super::{Input, Stretch};

/// Un la à 440 Hz, à 48 kHz, partout ; ou seulement à partir du rang
/// `onset`.
struct Tone {
    onset: i64,
}

impl Input for Tone {
    fn read(&mut self, k: i64, out: &mut [f32]) {
        for (rank, pair) in (k..).zip(out.as_chunks_mut::<2>().0) {
            #[expect(clippy::cast_precision_loss, reason = "rang d'un échantillon")]
            let phase = rank as f32 * 440.0 / 48_000.0;
            let sample = if rank >= self.onset {
                0.5 * (std::f32::consts::TAU * phase).sin()
            } else {
                0.0
            };
            *pair = [sample, sample];
        }
    }
}

/// `seconds` secondes de sortie de `stretch`, canal gauche, lues de
/// `input` par blocs de 480.
fn pulled(stretch: &mut Stretch, input: &mut impl Input, blocks: usize) -> Vec<f32> {
    let mut left = Vec::new();
    let mut block = vec![0.0; 960];
    for _ in 0..blocks {
        stretch.pull(&mut block, input);
        left.extend(block.iter().step_by(2));
    }
    left
}

/// La fréquence de `samples` à 48 kHz, par ses passages à zéro montants.
fn frequency(samples: &[f32]) -> f64 {
    let rising = samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    #[expect(clippy::cast_precision_loss, reason = "un compte et une durée")]
    let hertz = rising as f64 * 48_000.0 / samples.len() as f64;
    hertz
}

/// LE CRITÈRE du son accéléré : la hauteur est gardée, à 1 % près, à ×2,
/// ×4 et ×8, et le niveau d'un son tenu ne creuse pas.
///
/// Tue : un son lu plus vite sans étirement (la hauteur doublerait), des
/// fenêtres mal pondérées (le niveau battrait).
#[test]
fn a_faster_tone_keeps_its_pitch_and_its_level() {
    for speed in [2, 4, 8] {
        let mut stretch = Stretch::new(speed, 480);
        let left = pulled(&mut stretch, &mut Tone { onset: i64::MIN }, 100);
        let steady = &left[4_800..];
        let hertz = frequency(steady);
        assert!((hertz - 440.0).abs() < 4.4, "×{speed} : {hertz} Hz");
        let peak = steady
            .iter()
            .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        let trough = steady
            .chunks(480)
            .map(|block| {
                block
                    .iter()
                    .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
            })
            .fold(f32::MAX, f32::min);
        assert!(peak < 0.6 && trough > 0.35, "×{speed} : {trough} à {peak}");
    }
}

/// LE CRITÈRE du calage : un son qui commence au rang `r` de l'entrée
/// sort à `r / vitesse`, à une fenêtre près, comme l'horloge le dit.
///
/// Tue : des fenêtres prises à `m × HOP × vitesse` sans recentrer, qui
/// mettraient le son 75 ms en retard à ×8.
#[test]
fn the_output_stays_on_the_clock() {
    for speed in [2_i64, 4, 8] {
        let onset = 96_000;
        let mut stretch = Stretch::new(speed, 480);
        let left = pulled(&mut stretch, &mut Tone { onset }, 220);
        let heard = left.iter().position(|sample| sample.abs() > 0.05);
        let heard = i64::try_from(heard.unwrap_or(usize::MAX)).unwrap_or(i64::MAX);
        let expected = onset / speed;
        assert!(
            (heard - expected).abs() <= 1_024,
            "×{speed} : entendu à {heard}, attendu à {expected}"
        );
    }
}

/// Le coût de l'étirement à ×4 : le temps de calcul d'une seconde de
/// sortie, sur un son synthétique. La PR rapporte la mesure en release ;
/// l'épreuve, jouée sans optimisation sur un poste chargé, ne garde
/// qu'une borne large : moins que le temps réel.
#[test]
#[allow(clippy::print_stderr)]
fn stretching_a_second_at_four_costs_little() {
    let mut stretch = Stretch::new(4, 480);
    let began = Instant::now();
    let left = pulled(&mut stretch, &mut Tone { onset: i64::MIN }, 100);
    let spent = began.elapsed();
    assert_eq!(left.len(), 48_000);
    eprintln!("SV-481 : étirement ×4, une seconde de son en {spent:?}");
    assert!(spent.as_millis() < 1_000, "{spent:?} pour une seconde");
}
