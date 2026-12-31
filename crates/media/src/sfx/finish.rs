//! Ce que chaque bruitage traverse avant d'être écrit : une réverbération
//! courte, puis la mise au propre — composante continue retirée, queue
//! inaudible coupée, fondus d'entrée et de sortie, crête normalisée.
//!
//! **Pas de clic aux bords.** Un son qui commence ou finit sur une valeur
//! non nulle claque à la pose. Le fondu d'entrée dure une milliseconde,
//! assez court pour garder l'attaque d'un impact ; celui de sortie douze,
//! sur une queue déjà presque éteinte.

use super::dsp::{samples, time};

/// La crête de chaque bruitage, -1 dBFS : la marge d'un mélange qui
/// additionne, sans écrêter le fichier seul.
pub(super) const PEAK: f64 = 0.891_250_938_133_745_5;

/// Le seuil sous lequel la queue est coupée, relatif à la crête : -66 dB.
const TAIL: f64 = 5e-4;

/// Les retards des quatre peignes et des deux passe-tout, en
/// échantillons à 48 kHz, premiers entre eux pour ne pas résonner ensemble.
const COMBS: [usize; 4] = [1_559, 1_693, 1_811, 1_949];
const ALLPASSES: [usize; 2] = [601, 467];

/// `dry` suivi d'une salle de `size` (0 petite, 1 grande), mêlée à `mix` :
/// quatre peignes amortis en parallèle, deux passe-tout en série
/// (Schroeder). Le son s'allonge de la queue de la salle.
pub(super) fn reverb(dry: &[f64], size: f64, mix: f64) -> Vec<f64> {
    // Le son sec peut s'arrêter en pleine résonance : coupé net, il
    // claquerait au milieu de la queue de la salle, que le fondu final ne
    // touche pas.
    let mut dry = dry.to_vec();
    let fall = samples(0.01).min(dry.len());
    let end = dry.len();
    for index in 0..fall {
        dry[end - 1 - index] *= time(index) / time(fall);
    }
    let length = dry.len() + samples(0.15 + 0.6 * size);
    let feedback = 0.62 + 0.26 * size.clamp(0.0, 1.0);
    let mut combs: Vec<(Vec<f64>, f64)> = COMBS.map(|delay| (vec![0.0; delay], 0.0)).into();
    let mut passes: Vec<Vec<f64>> = ALLPASSES.map(|delay| vec![0.0; delay]).into();
    let mut out = Vec::with_capacity(length);
    for index in 0..length {
        let x = dry.get(index).copied().unwrap_or(0.0);
        let mut wet = 0.0;
        for (line, damped) in &mut combs {
            let slot = index % line.len();
            let y = line[slot];
            // Un passe-bas dans la boucle : les aigus s'éteignent avant
            // les graves, comme dans une pièce.
            *damped = 0.6 * y + 0.4 * *damped;
            line[slot] = x + feedback * *damped;
            wet += y;
        }
        wet *= 0.25;
        for line in &mut passes {
            let slot = index % line.len();
            let delayed = line[slot];
            line[slot] = wet + 0.5 * delayed;
            wet = delayed - 0.5 * wet;
        }
        out.push(x + mix * wet);
    }
    out
}

/// `raw` prêt à écrire, en entiers 16 bits : sans composante continue,
/// sa queue inaudible coupée, ses bords fondus, sa crête à [`PEAK`].
pub(super) fn finished(raw: &[f64]) -> Vec<i16> {
    let mut sound = centered(raw);
    trim(&mut sound);
    fade(&mut sound);
    let peak = sound.iter().fold(0.0_f64, |peak, x| peak.max(x.abs()));
    let gain = if peak > 0.0 { PEAK / peak } else { 0.0 };
    sound.iter().map(|x| quantized(x * gain)).collect()
}

/// `raw` sans composante continue : un passe-haut du premier ordre vers
/// 4 Hz, sous tout ce qu'un bruitage fait entendre.
fn centered(raw: &[f64]) -> Vec<f64> {
    let (mut last_in, mut last_out) = (0.0, 0.0);
    raw.iter()
        .map(|&x| {
            last_out = x - last_in + 0.9995 * last_out;
            last_in = x;
            last_out
        })
        .collect()
}

/// `sound` coupé cinq millisecondes après son dernier échantillon audible.
fn trim(sound: &mut Vec<f64>) {
    let peak = sound.iter().fold(0.0_f64, |peak, x| peak.max(x.abs()));
    let last = sound
        .iter()
        .rposition(|x| x.abs() > TAIL * peak)
        .unwrap_or(0);
    sound.truncate((last + samples(0.005)).min(sound.len()));
}

/// Les bords de `sound` fondus en demi-cosinus : une milliseconde à
/// l'entrée, douze à la sortie, un quart du son au plus.
fn fade(sound: &mut [f64]) {
    let quarter = sound.len() / 4;
    let (rise, fall) = (samples(0.001).min(quarter), samples(0.012).min(quarter));
    let curve = |index: usize, length: usize| {
        let x = time(index) / time(length).max(f64::MIN_POSITIVE);
        0.5 - 0.5 * (std::f64::consts::PI * x).cos()
    };
    for (index, sample) in sound.iter_mut().take(rise).enumerate() {
        *sample *= curve(index, rise);
    }
    let end = sound.len();
    for index in 0..fall {
        sound[end - 1 - index] *= curve(index, fall);
    }
}

/// `x`, de -1 à 1, en entier 16 bits arrondi.
#[expect(
    clippy::cast_possible_truncation,
    reason = "borné à ±32767 juste avant"
)]
pub(super) fn quantized(x: f64) -> i16 {
    (x.clamp(-1.0, 1.0) * f64::from(i16::MAX)).round() as i16
}
