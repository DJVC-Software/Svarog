//! La preuve d'un écart (SV-436, SV-457) : le rapport de deux médianes,
//! ses intervalles à 80 et 95 % et la probabilité que l'effet dépasse ×1,
//! tirés d'un même bootstrap semé, et la p-valeur que le contrôle des
//! fausses découvertes reçoit, tirée des rangs.
//!
//! Le bootstrap donne l'écart type `σ` de `ln(rapport)` ; l'effet se lit
//! comme une loi normale centrée sur `ln(effet)`. Les intervalles et
//! `P(effet > 1)` en sortent ensemble et restent cohérents : « solide »
//! (P ≥ 0,975) veut dire que l'intervalle à 95 % n'englobe pas ×1,
//! « probable » (P ≥ 0,90) que celui à 80 % ne l'englobe pas.
//!
//! La p-valeur ne vient pas de ce bootstrap : comptée dans ses tirages,
//! elle ne descendrait pas sous 1/500, trop gros pour Benjamini-Hochberg
//! sur des centaines d'écarts ; lue dans sa loi normale, elle est trop
//! petite dans les queues (une fois et demie trop de p < 0,01 sur des
//! posts sans effet). Le test des rangs ([`rank_test`]) y est juste.

use super::ranks::{erfc, rank_test};
use super::stats::{SplitMix, median, middle, resample};

/// Les rééchantillonnages : assez pour un écart type à quelques pour cent
/// près, assez peu pour que l'analyse de quelques centaines de posts tienne
/// dans une image.
pub(super) const ROUNDS: usize = 500;
/// L'écart des médianes en dessous duquel un écart, même prouvé, n'est pas
/// retenu : moins de 15 % ne vaut pas qu'on change sa façon de publier.
const MEANINGFUL: f64 = 1.15;
/// Les quantiles normaux des intervalles bilatéraux à 80 et 95 %.
pub(crate) const Z80: f64 = 1.281_551_565_545;
pub(crate) const Z95: f64 = 1.959_963_984_540;
/// Au-delà, `z` ne change plus rien et l'arithmétique reste finie.
pub(crate) const Z_MAX: f64 = 40.0;

/// Un rapport de médianes, ses intervalles et sa probabilité.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ratio {
    pub effect: f64,
    /// L'intervalle à 95 %.
    pub low: f64,
    pub high: f64,
    /// L'intervalle à 80 %.
    pub low80: f64,
    pub high80: f64,
    /// `ln(effet) / σ` : combien d'écarts types séparent l'effet de ×1.
    pub z: f64,
    /// La p-valeur du test des rangs.
    pub p: f64,
}

impl Ratio {
    /// La probabilité que l'effet soit du côté de ×1 où on l'a vu :
    /// `P(effet > 1)` au-dessus de ×1, `P(effet < 1)` en dessous.
    pub(crate) fn certainty(&self) -> f64 {
        1.0 - 0.5 * erfc(self.z.abs() / std::f64::consts::SQRT_2)
    }

    /// Vrai si l'écart est assez grand pour qu'on en tienne compte.
    pub(crate) fn meaningful(&self) -> bool {
        !(1.0 / MEANINGFUL..MEANINGFUL).contains(&self.effect)
    }
}

/// Le rapport des médianes de `with` et `without` et sa preuve, par
/// bootstrap semé par `seed` ; rien si l'un des côtés est vide ou de
/// médiane nulle.
pub(crate) fn ratio(with: &[f64], without: &[f64], seed: u64) -> Option<Ratio> {
    let effect = positive(median(with)?)? / positive(median(without)?)?;
    let mut rng = SplitMix(seed);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let drawn: Vec<f64> = (0..ROUNDS)
        .filter_map(|_| {
            resample(with, &mut rng, &mut a);
            resample(without, &mut rng, &mut b);
            Some((positive(middle(&mut a)?)? / positive(middle(&mut b)?)?).ln())
        })
        .collect();
    let spread = deviation(&drawn)?;
    let centre = effect.ln();
    let z = if spread > 0.0 {
        centre / spread
    } else if centre.abs() > f64::EPSILON {
        // Tous les tirages égaux : l'écart ne bouge pas d'un tirage à l'autre.
        Z_MAX * centre.signum()
    } else {
        0.0
    };
    let bound = |width: f64| (centre + width * spread).exp();
    Some(Ratio {
        effect,
        low: bound(-Z95),
        high: bound(Z95),
        low80: bound(-Z80),
        high80: bound(Z80),
        z: z.clamp(-Z_MAX, Z_MAX),
        p: rank_test(with, without),
    })
}

/// L'écart type de `values` ; rien s'il y en a moins de deux.
fn deviation(values: &[f64]) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let count = super::stats::as_f64(values.len());
    let mean = values.iter().sum::<f64>() / count;
    let square = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
    Some((square / (count - 1.0)).sqrt())
}

fn positive(value: f64) -> Option<f64> {
    (value > 0.0).then_some(value)
}
