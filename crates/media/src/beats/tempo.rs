//! Le tempo et les temps, lus sur l'enveloppe d'attaque (`onset.rs`).
//!
//! **La période** est le décalage qui ressemble le plus l'enveloppe à
//! elle-même (autocorrélation), entre 70 et 180 BPM, avec une préférence
//! douce autour de 120 : sans elle, une musique à 120 BPM se lirait aussi
//! bien à 60, et l'agent poserait ses coupes un temps sur deux.
//!
//! **La phase** est le décalage de la grille qui ramasse le plus
//! d'attaque. **Chaque temps** est ensuite recalé sur le pic voisin, à
//! ±10 % de la période : une musique jouée dérive, et la grille doit la
//! suivre plutôt que de s'en écarter.
//!
//! **Le tempo rendu** est la pente des temps suivis (moindres carrés), pas
//! la période entière en pas : un pas fait 10 ms, et 120 BPM lu à un pas
//! près serait 117,6 ou 122,4.

/// Les pas d'enveloppe par seconde.
const PER_SECOND: f32 = 100.0;
/// Les bornes du tempo cherché, en BPM.
const SLOWEST: f32 = 70.0;
const FASTEST: f32 = 180.0;
/// La part de son énergie qu'une enveloppe doit retrouver décalée d'une
/// période pour avoir un tempo : des clics y retrouvent presque tout, des
/// attaques sans retour régulier — une voix — presque rien.
const REGULAR: f32 = 0.1;
/// Le flux du 99ᵉ centile en deçà duquel un son n'a pas d'attaque.
const ATTACK: f32 = 5.0;

/// La période des temps de `onset`, en pas ; `None` sans attaque, ou pour
/// une enveloppe plus courte que deux périodes lentes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "des décalages de quelques dizaines de pas"
)]
pub(super) fn period(onset: &[f32]) -> Option<usize> {
    let (shortest, longest) = (
        (60.0 * PER_SECOND / FASTEST) as usize,
        (60.0 * PER_SECOND / SLOWEST) as usize,
    );
    if onset.len() < 2 * longest || !attacked(onset) {
        return None;
    }
    let mean = onset.iter().sum::<f32>() / onset.len() as f32;
    let centered: Vec<f32> = onset.iter().map(|value| value - mean).collect();
    let likeness = |lag: usize| -> f32 {
        centered
            .iter()
            .zip(&centered[lag..])
            .map(|(a, b)| a * b)
            .sum()
    };
    let score = |lag: usize| {
        let bpm = 60.0 * PER_SECOND / lag as f32;
        let preference = (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp();
        likeness(lag) * preference
    };
    let best = (shortest..longest).max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
    // Des attaques sans retour régulier trouvent toujours un « meilleur »
    // décalage : il ne vaut un tempo que s'il ressemble assez l'enveloppe à
    // elle-même.
    (likeness(best) >= REGULAR * likeness(0)).then_some(best)
}

/// Vrai si un pas sur cent au moins porte une attaque franche.
///
/// Un son tenu fait onduler son spectre — un sinus à 440 Hz revient sur
/// lui-même tous les quelques pas — et cette ondulation est aussi régulière
/// qu'un tempo ; elle reste bien plus faible qu'une attaque. Mesuré : le
/// flux d'un sinus ne dépasse jamais 3,1, un clic à 0,4 de la pleine
/// échelle en fait plus de 80.
fn attacked(onset: &[f32]) -> bool {
    let mut sorted = onset.to_vec();
    sorted.sort_unstable_by(f32::total_cmp);
    sorted
        .get(sorted.len() * 99 / 100)
        .is_some_and(|value| *value >= ATTACK)
}

/// Les temps de `onset` à la période `period`, en pas : la meilleure phase,
/// puis chaque temps recalé sur le pic voisin.
pub(super) fn track(onset: &[f32], period: usize) -> Vec<usize> {
    let sums: Vec<f32> = (0..period)
        .map(|start| onset.iter().skip(start).step_by(period).sum())
        .collect();
    let phase = loudest(&sums);
    let tolerance = (period / 10).max(1);
    let mut beats = Vec::new();
    let mut at = phase;
    while at < onset.len() {
        let from = at.saturating_sub(tolerance);
        let to = (at + tolerance + 1).min(onset.len());
        let window = &onset[from..to];
        // Un temps sans attaque garde sa place sur la grille.
        if window.iter().any(|value| *value > 0.0) {
            at = from + loudest(window);
        }
        beats.push(at);
        at += period;
    }
    beats
}

/// Le rang du plus grand élément de `values`, le premier à égalité.
pub(super) fn loudest(values: &[f32]) -> usize {
    values
        .iter()
        .enumerate()
        .fold((0, f32::MIN), |best, (rank, value)| {
            if *value > best.1 {
                (rank, *value)
            } else {
                best
            }
        })
        .0
}

/// La durée moyenne d'un temps de `beats`, en pas, par la pente des
/// moindres carrés ; `None` pour moins de deux temps.
#[expect(
    clippy::cast_precision_loss,
    reason = "des rangs et des pas bien en deçà de 2^52"
)]
pub(super) fn slope(beats: &[usize]) -> Option<f64> {
    if beats.len() < 2 {
        return None;
    }
    let n = beats.len() as f64;
    let mean_rank = (n - 1.0) / 2.0;
    let mean_step = beats.iter().map(|beat| *beat as f64).sum::<f64>() / n;
    let (mut covariance, mut variance) = (0.0, 0.0);
    for (rank, beat) in beats.iter().enumerate() {
        let dx = rank as f64 - mean_rank;
        covariance += dx * (*beat as f64 - mean_step);
        variance += dx * dx;
    }
    Some(covariance / variance)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une enveloppe d'un pic tous les `period` pas, le premier en `phase`.
    fn pulses(len: usize, period: usize, phase: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                if i >= phase && (i - phase).is_multiple_of(period) {
                    10.0
                } else {
                    0.0
                }
            })
            .collect()
    }

    #[test]
    fn the_period_of_regular_pulses_is_their_spacing() {
        assert_eq!(period(&pulses(1_000, 50, 7)), Some(50));
        assert_eq!(period(&pulses(1_000, 40, 0)), Some(40));
    }

    #[test]
    fn an_envelope_without_regular_returns_has_no_period() {
        // Des attaques à des écarts tous différents.
        let mut onset = vec![0.0; 1_000];
        let mut at = 0;
        for gap in 31..60 {
            at += gap;
            if at < onset.len() {
                onset[at] = 10.0;
            }
        }
        assert_eq!(period(&onset), None);
    }

    #[test]
    fn a_silent_or_short_envelope_has_no_period() {
        assert_eq!(period(&[0.0; 1_000]), None);
        assert_eq!(period(&pulses(100, 50, 0)), None);
    }

    #[test]
    fn tracking_finds_the_phase_and_follows_each_pulse() {
        let beats = track(&pulses(500, 50, 13), 50);
        assert_eq!(beats, vec![13, 63, 113, 163, 213, 263, 313, 363, 413, 463]);
    }

    #[test]
    fn tracking_follows_a_drifting_pulse_within_a_tenth_of_the_period() {
        let mut onset = vec![0.0; 300];
        for beat in [10, 62, 114, 166, 218, 270] {
            onset[beat] = 10.0;
        }
        assert_eq!(track(&onset, 50), vec![10, 62, 114, 166, 218, 270]);
    }

    #[test]
    fn the_slope_of_evenly_spaced_beats_is_their_spacing() {
        let slope = slope(&[3, 53, 103, 154, 203]).unwrap_or_default();
        assert!((slope - 50.0).abs() < 0.2, "{slope}");
        assert_eq!(super::slope(&[3]), None);
    }
}
