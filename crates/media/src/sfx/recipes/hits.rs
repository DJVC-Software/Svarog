//! Les coups : un sinus grave dont la hauteur tombe vite (le « corps »),
//! sous une attaque de bruit (le « claquement »), saturés ensemble.
//!
//! **Le grave reste grave.** Un boom ou un thud se reconnaissent à leur
//! énergie sous 120 Hz : la saturation, qui donne du poids sur de petites
//! enceintes, ajoute des harmoniques que le passe-bas final reprend.

use std::f64::consts::TAU;

use super::Take;
use crate::sfx::dsp::{Biquad, Phase, Shape, drive, lerp, samples, smooth, strike, time};
use crate::sfx::finish::reverb;

/// Une chute de hauteur : de `from` à `to` Hz, de constante `fall`.
fn falling(t: f64, from: f64, to: f64, fall: f64) -> f64 {
    to + (from - to) * (-t / fall).exp()
}

/// Une explosion lointaine : un sinus de 110 Hz qui tombe vers 30 à 45,
/// long, son harmonique deux, et un souffle étouffé à l'attaque.
pub(super) fn boom(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(1.7, 2.6, s);
    let (floor, decay) = (lerp(44.0, 31.0, s), lerp(0.45, 0.8, s));
    let mut body = Phase::default();
    let mut puff = Biquad::new(Shape::Low, 700.0, 0.7);
    let mut close = Biquad::new(Shape::Low, 140.0, 0.8);
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let phase = body.step(falling(t, 115.0, floor, 0.09));
        let tone = (TAU * phase).sin() + 0.18 * (2.0 * TAU * phase).sin();
        let air = puff.run(take.noise.white()) * (-t / 0.02).exp();
        let hit = tone * strike(t, 0.004, decay) + 0.6 * air;
        out.push(close.run(drive(hit, 2.2)));
    }
    out
}

/// Un choc franc : un craquement aigu de quelques millisecondes, un
/// claquement médium, un corps grave, et la pièce qui répond.
pub(super) fn impact(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.8, 1.3, s);
    let (pitch, decay) = (lerp(75.0, 52.0, s), lerp(0.18, 0.32, s));
    let mut crack = Biquad::new(Shape::Band, 2_600.0, 0.8);
    let mut snap = Biquad::new(Shape::Band, lerp(1_400.0, 900.0, s), 1.2);
    let mut body = Phase::default();
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let white = take.noise.white();
        let high = crack.run(white) * (-t / 0.006).exp();
        let mid = snap.run(white) * (-t / 0.05).exp();
        let low = body.sine(falling(t, pitch + 90.0, pitch, 0.03)) * strike(t, 0.002, decay);
        out.push(drive(1.6 * high + 1.2 * mid + low, 2.5));
    }
    reverb(&out, 0.55, 0.22)
}

/// Un coup sourd, un poing sur une table : un corps court vers 60 à
/// 80 Hz et un bruit étouffé, sans aigu.
pub(super) fn thud(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(0.35, 0.55, s);
    let (pitch, decay) = (lerp(82.0, 58.0, s), lerp(0.07, 0.12, s));
    let mut muffled = Biquad::new(Shape::Low, lerp(500.0, 300.0, s), 0.7);
    let mut close = Biquad::new(Shape::Low, 900.0, 0.7);
    let mut body = Phase::default();
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let tone = body.sine(falling(t, pitch + 60.0, pitch, 0.02)) * strike(t, 0.003, decay);
        let knock = muffled.run(take.noise.white()) * (-t / 0.03).exp();
        out.push(close.run(drive(tone + 1.5 * knock, 1.6)));
    }
    reverb(&out, 0.1, 0.06)
}

/// Un grondement : du bruit brun sous 100 Hz, un sinus de 38 Hz qui
/// ondule, battus lentement, qui enflent puis s'éteignent.
pub(super) fn rumble(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(2.2, 3.4, s);
    let (cutoff, beat) = (lerp(110.0, 70.0, s), lerp(1.5, 3.5, s));
    let mut first = Biquad::new(Shape::Low, cutoff, 0.7);
    let mut second = Biquad::new(Shape::Low, cutoff, 0.7);
    let mut close = Biquad::new(Shape::Low, 250.0, 0.7);
    let mut sub = Phase::default();
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let swell = smooth(t / 0.6) * smooth((seconds - t) / 0.9);
        let throb = 1.0 + 0.35 * (TAU * beat * t).sin();
        let ground = second.run(first.run(take.noise.brown()));
        let hum = sub.sine(38.0 + 3.0 * (TAU * 0.7 * t).sin());
        out.push(close.run(drive((4.0 * ground + 0.4 * hum) * throb * swell, 2.5)));
    }
    out
}
