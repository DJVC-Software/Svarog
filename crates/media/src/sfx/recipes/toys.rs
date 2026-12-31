//! Les jouets : des sons tonals et courts, de dessin animé ou
//! d'interface — une bulle (pop), un déclic (click), un ressort (boing),
//! une clochette (ding).
//!
//! **Une hauteur, des harmoniques.** Ce qui distingue ces sons d'un bip
//! est ce qui bouge autour de la fondamentale : la hauteur qui glisse
//! d'une bulle, le vibrato amorti d'un ressort, les partiels d'une cloche
//! qui s'éteignent chacun à son rythme.

use std::f64::consts::TAU;

use super::Take;
use crate::sfx::dsp::{Biquad, Phase, Shape, among, drive, lerp, samples, strike, time};
use crate::sfx::finish::reverb;

/// Une bulle qui éclate : un sinus qui monte d'une octave en quelques
/// millisecondes, un petit claquement aigu à l'attaque.
pub(super) fn pop(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.1, 0.16, s);
    let root = lerp(320.0, 540.0, s);
    let mut bubble = Phase::default();
    let mut tick = Biquad::new(Shape::High, 3_000.0, 0.7);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let pitch = root * (1.0 + 1.2 * (1.0 - (-t / 0.008).exp()));
        let tone = bubble.sine(pitch) * strike(t, 0.001, 0.025);
        let click = tick.run(take.noise.white()) * (-t / 0.002).exp();
        out.push(drive(tone + 0.3 * click, 1.3));
    }
    reverb(&out, 0.15, 0.08)
}

/// Un déclic : un bruit bref et résonant, un éclat tonal, et pour une
/// variante sur deux le second temps d'un interrupteur.
pub(super) fn click(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.04, 0.07, s);
    let double = among(s, [0.0, 1.0, 0.0, 1.0]) > 0.5;
    let mut resonance = Biquad::new(Shape::Band, lerp(2_500.0, 4_500.0, s), 3.0);
    let mut ping = Phase::default();
    let pitch = lerp(1_800.0, 3_000.0, 1.0 - s);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let again = if double && t > 0.011 {
            0.6 * (-(t - 0.011) / 0.0015).exp()
        } else {
            0.0
        };
        let burst = (-t / 0.0015).exp() + again;
        let body = resonance.run(take.noise.white()) * burst;
        out.push(3.0 * body + 0.5 * ping.sine(pitch) * (-t / 0.004).exp());
    }
    reverb(&out, 0.05, 0.05)
}

/// Un ressort : une fondamentale et ses harmoniques deux et trois, un
/// vibrato rapide qui s'amortit, une hauteur qui retombe un peu.
pub(super) fn boing(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.7, 1.1, s);
    let (root, wobble) = (lerp(300.0, 180.0, s), lerp(9.0, 14.0, s));
    let mut spring = Phase::default();
    let mut pluck = Biquad::new(Shape::Band, 1_000.0, 2.0);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let vibrato = 1.0 + 0.35 * (-t / 0.25).exp() * (TAU * wobble * t).sin();
        let sag = 1.0 - 0.15 * (t / seconds);
        let phase = TAU * spring.step(root * vibrato * sag);
        let tone = phase.sin() + 0.35 * (2.0 * phase).sin() + 0.15 * (3.0 * phase).sin();
        let level = strike(t, 0.002, lerp(0.25, 0.4, s));
        let attack = pluck.run(take.noise.white()) * (-t / 0.01).exp();
        out.push(drive(tone * level + 0.5 * attack, 1.8));
    }
    reverb(&out, 0.3, 0.1)
}

/// Les partiels d'une clochette : rapport à la fondamentale, amplitude,
/// constante de décroissance en secondes. Les harmoniques entiers font la
/// note ; 2,76 et le léger désaccord du premier, le battement d'un métal.
const PARTIALS: [(f64, f64, f64); 7] = [
    (1.0, 1.0, 1.2),
    (1.003, 0.3, 1.0),
    (2.0, 0.5, 0.7),
    (2.76, 0.12, 0.5),
    (3.0, 0.28, 0.45),
    (4.0, 0.15, 0.3),
    (5.0, 0.08, 0.22),
];

/// Une clochette, do, la, mi ou sol aigus, frappée puis laissée sonner.
pub(super) fn ding(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(2.4, 3.2, s);
    let root = among(s, [1_046.5, 880.0, 1_318.5, 784.0]);
    let mut phases = PARTIALS.map(|_| Phase::default());
    let mut strike_noise = Biquad::new(Shape::High, 4_000.0, 0.7);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let ring: f64 = phases
            .iter_mut()
            .zip(PARTIALS)
            .map(|(phase, (ratio, level, decay))| {
                phase.sine(root * ratio) * level * strike(t, 0.002, decay)
            })
            .sum();
        let hit = strike_noise.run(take.noise.white()) * (-t / 0.003).exp();
        out.push(0.5 * ring + 0.15 * hit);
    }
    reverb(&out, 0.7, 0.25)
}
