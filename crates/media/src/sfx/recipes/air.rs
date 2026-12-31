//! Les souffles : du bruit filtré dont la bande balaie le spectre, qui
//! passe (whoosh, swoosh), monte (riser) ou descend (downlifter).
//!
//! **Le filtre suit l'enveloppe.** Un objet qui passe devant l'oreille est
//! plus fort et plus brillant à l'instant où il est le plus près : la
//! fréquence centrale de la bande monte et retombe avec le volume. Elle
//! est réaccordée toutes les [`RETUNE`] échantillons, assez souvent pour
//! que le balayage soit continu, assez peu pour rester rapide.

use super::Take;
use crate::sfx::dsp::{Biquad, Phase, Shape, among, drive, lerp, samples, smooth, time};
use crate::sfx::finish::reverb;

/// Le pas de réaccord des filtres balayés, en échantillons.
const RETUNE: usize = 32;

/// Un passage d'air : une bosse de volume, et la bande qui la suit.
struct Pass {
    seconds: f64,
    /// L'instant du plus près, en part de la durée.
    apex: f64,
    /// Le centre de la bande au repos et au plus près, en Hz.
    low: f64,
    high: f64,
    q: f64,
    /// Le niveau du corps, une bande de bruit brun autour de 250 Hz.
    body: f64,
}

/// La bosse d'un passage, de 0 à 1 et retour.
fn hump(t: f64, pass: &Pass) -> f64 {
    let apex = pass.seconds * pass.apex;
    if t < apex {
        smooth(t / apex).powf(1.4)
    } else {
        smooth(1.0 - (t - apex) / (pass.seconds - apex)).powf(1.8)
    }
}

/// Le passage `pass` : une bande balayée sur du bruit blanc, un corps
/// de bruit brun, une salle courte.
fn passing(take: &mut Take, pass: &Pass) -> Vec<f64> {
    let mut band = Biquad::new(Shape::Band, pass.low, pass.q);
    let mut body = Biquad::new(Shape::Band, 250.0, 0.8);
    let mut out = Vec::with_capacity(samples(pass.seconds));
    for index in 0..samples(pass.seconds) {
        let level = hump(time(index), pass);
        if index % RETUNE == 0 {
            band.tune(pass.low * (pass.high / pass.low).powf(level), pass.q);
        }
        let air = band.run(take.noise.white());
        let low = body.run(take.noise.brown());
        out.push(drive((1.4 * air + pass.body * low) * level, 1.6));
    }
    reverb(&out, 0.5, 0.18)
}

/// Un objet qui passe : une demi-seconde à plus d'une, grave à moyen.
pub(super) fn whoosh(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let pass = Pass {
        seconds: lerp(0.55, 1.15, s),
        apex: lerp(0.42, 0.6, s),
        low: lerp(220.0, 300.0, s),
        high: lerp(2_000.0, 3_200.0, 1.0 - s),
        q: lerp(2.0, 2.8, s),
        body: 0.15,
    };
    passing(take, &pass)
}

/// Un geste vif : court, aigu, l'attaque plus rapide que la retombée.
pub(super) fn swoosh(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let pass = Pass {
        seconds: lerp(0.26, 0.46, s),
        apex: lerp(0.3, 0.4, s),
        low: lerp(900.0, 1_300.0, s),
        high: lerp(5_500.0, 8_500.0, s),
        q: lerp(2.4, 3.2, s),
        body: 0.0,
    };
    passing(take, &pass)
}

/// Une montée : la bande et trois dents de scie désaccordées montent
/// ensemble, le volume aussi, jusqu'à la coupure nette de la fin.
pub(super) fn riser(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(1.6, 3.0, s);
    let root = among(s, [110.0, 130.8, 146.8, 164.8]);
    let mut band = Biquad::new(Shape::Band, 200.0, 1.4);
    let mut tone = Biquad::new(Shape::Low, 400.0, 0.9);
    let mut saws = [Phase::default(), Phase::default(), Phase::default()];
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let u = t / seconds;
        if index % RETUNE == 0 {
            band.tune(200.0 * 45.0_f64.powf(u.powf(1.3)), 1.4);
            tone.tune(300.0 + 6_000.0 * u * u, 0.9);
        }
        let pitch = root * 4.0_f64.powf(u);
        let chord: f64 = saws
            .iter_mut()
            .zip([0.993, 1.0, 1.007])
            .map(|(saw, detune)| saw.saw(pitch * detune))
            .sum();
        let flutter =
            1.0 - 0.25 * s * (0.5 + 0.5 * (std::f64::consts::TAU * (4.0 + 14.0 * u) * t).sin());
        let air = band.run(take.noise.white()) * 1.6;
        let level = u.powf(1.8) * flutter;
        out.push(drive((air + 0.22 * tone.run(chord)) * level, 1.5));
    }
    reverb(&out, 0.6, 0.2)
}

/// Une descente : l'inverse du riser, qui s'éteint en tombant vers le
/// grave, avec un sinus qui glisse de trois octaves.
pub(super) fn downlifter(take: &mut Take) -> Vec<f64> {
    let s = take.s;
    let seconds = lerp(1.4, 2.6, s);
    let start = lerp(660.0, 990.0, 1.0 - s);
    let mut band = Biquad::new(Shape::Band, 8_000.0, 1.2);
    let mut sine = Phase::default();
    let mut out = Vec::with_capacity(samples(seconds));
    for index in 0..samples(seconds) {
        let t = time(index);
        let u = t / seconds;
        if index % RETUNE == 0 {
            band.tune(8_000.0 * (150.0_f64 / 8_000.0).powf(u.powf(0.7)), 1.2);
        }
        let attack = smooth(t / 0.02);
        let level = attack * (1.0 - u).powf(1.6);
        let glide = sine.sine(start * 0.125_f64.powf(u));
        let air = band.run(take.noise.white()) * 1.5;
        out.push(drive((air + 0.3 * glide) * level, 1.4));
    }
    reverb(&out, 0.7, 0.25)
}
