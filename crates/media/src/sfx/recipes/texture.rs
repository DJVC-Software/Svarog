//! Les matières : des sons faits d'événements plutôt que d'une note — le
//! crépitement d'une friture (sizzle), les accidents d'un signal
//! numérique (glitch), un disque qu'on gratte (scratch).

use std::f64::consts::TAU;

use super::Take;
use crate::sfx::dsp::{Biquad, Phase, Shape, drive, lerp, samples, smooth, time};
use crate::sfx::finish::reverb;

/// Une friture : un souffle aigu, et des crépitements semés au hasard
/// de la graine, chacun résonant dans une bande haute.
pub(super) fn sizzle(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(1.0, 1.8, s);
    let density = lerp(0.002, 0.005, s);
    let mut hiss = Biquad::new(Shape::High, lerp(4_000.0, 6_000.0, s), 0.7);
    let mut crackle = Biquad::new(Shape::Band, lerp(3_000.0, 7_000.0, 1.0 - s), 4.0);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let spark = if take.noise.unit() < density {
            0.5 + 0.5 * take.noise.unit()
        } else {
            0.0
        };
        let level = smooth(t / 0.05) * (1.0 - smooth((t - 0.6 * seconds) / (0.4 * seconds)));
        let flutter = 1.0 + 0.3 * (TAU * 23.0 * t).sin();
        let grain = 0.4 * hiss.run(take.noise.white()) * flutter;
        out.push(drive((grain + 6.0 * crackle.run(spark)) * level, 1.5));
    }
    reverb(&out, 0.2, 0.08)
}

/// Une tranche de glitch : sa durée, et ce qu'elle joue.
#[derive(Clone, Copy)]
enum Slice {
    /// Un carré à la fréquence donnée, ses aigus repliés à dessein.
    Square(f64),
    /// Du bruit tenu tous les `n` échantillons et réduit à quelques bits.
    Crushed(usize, f64),
    /// Un trou.
    Gap,
}

/// La tranche que la graine tire.
fn slice(take: &mut Take) -> Slice {
    let pick = take.noise.unit();
    if pick < 0.4 {
        Slice::Square(lerp(180.0, 2_800.0, take.noise.unit()))
    } else if pick < 0.8 {
        let hold = 4 + samples(take.noise.unit() * 0.0004);
        Slice::Crushed(hold, lerp(3.0, 6.0, take.noise.unit()).round())
    } else {
        Slice::Gap
    }
}

/// Un signal numérique qui déraille : des tranches de 15 à 60 ms, carrés,
/// bruits écrasés ou trous, et une tranche sur quatre rejoue la
/// précédente, comme un tampon qui bégaie.
pub(super) fn glitch(take: &mut Take) -> Vec<f64> {
    let seconds = lerp(0.35, 0.6, take.s);
    let total = samples(seconds);
    let mut out: Vec<f64> = Vec::with_capacity(total);
    let mut square = Phase::default();
    while out.len() < total {
        let length = samples(lerp(0.015, 0.06, take.noise.unit())).min(total - out.len());
        let start = out.len();
        if take.noise.unit() < 0.25 && start >= length {
            out.extend_from_within(start - length..start);
            continue;
        }
        let kind = slice(take);
        let mut held = 0.0;
        for offset in 0..length {
            // Une rampe d'une demi-milliseconde aux bords de chaque tranche
            // garde les sauts francs sans les faire claquer.
            let edge = smooth(time(offset.min(length - offset)) / 0.0005);
            let x = match kind {
                Slice::Square(hz) => {
                    if square.step(hz) < 0.5 {
                        0.6
                    } else {
                        -0.6
                    }
                }
                Slice::Crushed(every, bits) => {
                    if offset % every == 0 {
                        let steps = 2.0_f64.powf(bits);
                        held = (take.noise.white() * steps).round() / steps;
                    }
                    held
                }
                Slice::Gap => 0.0,
            };
            out.push(x * edge);
        }
    }
    reverb(&out, 0.1, 0.05)
}

/// Le disque : une voyelle chantée (une dent de scie dans deux
/// formants) sur un peu de souffle, une seconde, que la main lit ensuite.
fn record(take: &mut Take, pitch: f64) -> Vec<f64> {
    let mut voice = Phase::default();
    let mut first = Biquad::new(Shape::Band, 700.0, 2.0);
    let mut second = Biquad::new(Shape::Band, 1_200.0, 2.5);
    (0..samples(1.0))
        .map(|_| {
            let saw = voice.saw(pitch);
            first.run(saw) + 0.7 * second.run(saw) + 0.08 * take.noise.white()
        })
        .collect()
}

/// Un scratch : la tête de lecture va et vient sur le disque, la vitesse
/// en sinus. La hauteur suit la vitesse, le volume aussi : le son s'éteint
/// à chaque retournement de la main, comme sur une platine.
pub(super) fn scratch(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.45, 0.8, s);
    let strokes = lerp(5.0, 3.0, s);
    let disc = record(take, lerp(160.0, 220.0, s));
    let mut low = Biquad::new(Shape::High, 150.0, 0.7);
    // La plus grande vitesse de la main, une fois et demie celle du
    // disque : l'amplitude du va-et-vient, en secondes de disque.
    let reach = 1.5 / (TAU * strokes);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let speed = (TAU * strokes * t).sin();
        let head = 0.3 + reach * (1.0 - (TAU * strokes * t).cos());
        let x = read(&disc, head / time(1)) * speed.abs().sqrt();
        out.push(drive(low.run(x), 1.4));
    }
    reverb(&out, 0.15, 0.06)
}

/// `disc` lu à la position fractionnaire `at`, entre ses deux voisins.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "une position positive, bornée par la longueur du disque"
)]
fn read(disc: &[f64], at: f64) -> f64 {
    let at = at.clamp(0.0, (disc.len().saturating_sub(2)) as f64);
    let index = at.floor() as usize;
    let fraction = at - at.floor();
    let here = disc.get(index).copied().unwrap_or(0.0);
    let next = disc.get(index + 1).copied().unwrap_or(0.0);
    here + (next - here) * fraction
}
