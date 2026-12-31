//! Les temps forts et les drops, lus sur les temps suivis (`tempo.rs`).
//!
//! **Un temps fort** ouvre une mesure de quatre temps : des quatre phases
//! possibles, celle dont les temps ramassent le plus d'attaque. La musique
//! que l'utilisateur monte est à quatre temps ; une mesure à trois se lit
//! comme une mesure à quatre décalée, ce que la fenêtre montre et que
//! l'agent voit.
//!
//! **Un drop** est une montée brutale de l'énergie : la moyenne des deux
//! secondes qui suivent dépasse celle des deux qui précèdent de plus de
//! [`JUMP`] (l'énergie ramenée à son maximum). Il se cale sur le temps fort
//! le plus proche ; deux drops sont à plus de [`APART`] pas l'un de
//! l'autre, le plus fort gardé, et [`KEPT`] au plus.

use super::tempo::loudest;

/// Les pas d'une seconde d'énergie.
const SECOND: usize = 100;
/// La montée d'énergie qui fait un drop, en part du maximum.
const JUMP: f32 = 0.12;
/// L'écart minimal entre deux drops, en pas : quatre secondes.
const APART: usize = 400;
/// Le plus de drops rendus.
const KEPT: usize = 6;

/// Un drop : le temps fort où il tombe, en pas, et sa force en millièmes
/// de l'énergie maximale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Jump {
    pub(super) at: usize,
    pub(super) strength: u16,
}

/// Les temps forts parmi `beats`, en pas.
pub(super) fn bars(onset: &[f32], beats: &[usize]) -> Vec<usize> {
    let attack = |phase: usize| -> f32 {
        beats
            .iter()
            .skip(phase)
            .step_by(4)
            .filter_map(|beat| onset.get(*beat))
            .sum()
    };
    let sums: Vec<f32> = (0..4).map(attack).collect();
    beats
        .iter()
        .skip(loudest(&sums))
        .step_by(4)
        .copied()
        .collect()
}

/// Les drops de l'énergie `rms`, calés sur `bars`, dans l'ordre du temps.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une part de l'énergie maximale, entre 0 et 1, en millièmes"
)]
pub(super) fn drops(rms: &[f32], bars: &[usize]) -> Vec<Jump> {
    let energy = per_second(rms);
    let mut jumps: Vec<Jump> = (2..energy.len().saturating_sub(2))
        .filter_map(|second| {
            let rise = f32::midpoint(energy[second], energy[second + 1])
                - f32::midpoint(energy[second - 2], energy[second - 1]);
            (rise > JUMP).then(|| Jump {
                at: nearest(bars, second * SECOND),
                strength: (rise * 1_000.0).round() as u16,
            })
        })
        .collect();
    jumps.sort_by(|a, b| b.strength.cmp(&a.strength).then(a.at.cmp(&b.at)));
    let mut kept: Vec<Jump> = Vec::new();
    for jump in jumps {
        if kept.len() < KEPT && kept.iter().all(|other| other.at.abs_diff(jump.at) > APART) {
            kept.push(jump);
        }
    }
    kept.sort_by_key(|jump| jump.at);
    kept
}

/// L'énergie moyenne de chaque seconde, ramenée à son maximum.
#[expect(clippy::cast_precision_loss, reason = "cent pas au plus")]
fn per_second(rms: &[f32]) -> Vec<f32> {
    let means: Vec<f32> = rms
        .chunks(SECOND)
        .map(|second| second.iter().sum::<f32>() / second.len() as f32)
        .collect();
    let top = means.iter().copied().fold(0.0_f32, f32::max);
    if top <= 0.0 {
        return vec![0.0; means.len()];
    }
    means.iter().map(|mean| mean / top).collect()
}

/// Le temps fort de `bars` le plus proche de `step`, ou `step` sans temps
/// fort.
fn nearest(bars: &[usize], step: usize) -> usize {
    bars.iter()
        .copied()
        .min_by_key(|bar| bar.abs_diff(step))
        .unwrap_or(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_start_on_the_accented_phase() {
        let beats: Vec<usize> = (0..16).map(|beat| beat * 50).collect();
        let mut onset = vec![0.5; 800];
        for accent in [100, 300, 500, 700] {
            onset[accent] = 1.0;
        }
        assert_eq!(bars(&onset, &beats), vec![100, 300, 500, 700]);
    }

    #[test]
    fn a_sudden_rise_of_energy_is_a_drop_on_the_nearest_bar() {
        let mut rms = vec![0.1; 10 * SECOND];
        rms[6 * SECOND..].fill(1.0);
        let drops = drops(&rms, &[0, 205, 410, 615, 820]);
        assert_eq!(drops.len(), 1, "{drops:?}");
        assert_eq!(drops[0].at, 615);
        assert!(drops[0].strength > 400, "{drops:?}");
    }

    #[test]
    fn steady_energy_has_no_drop() {
        assert!(drops(&[0.3; 1_000], &[0, 200, 400]).is_empty());
    }
}
