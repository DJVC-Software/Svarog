//! Les briques de la synthèse : un bruit à graine, un filtre biquad, un
//! oscillateur à phase accumulée, des enveloppes et une saturation douce.
//!
//! **Tout en `f64`, rien de tiré au hasard du système.** Le bruit est un
//! xorshift64* semé par le nom et la variante : la même graine rend la
//! même suite, d'une génération à l'autre, ce que le déterminisme exige.

use std::f64::consts::{PI, TAU};

/// La fréquence d'échantillonnage des bruitages, celle du mélange.
pub(super) const RATE: u32 = 48_000;

/// [`RATE`] en flottant, pour les calculs de phase.
const HZ: f64 = 48_000.0;

/// Le nombre d'échantillons de `seconds` secondes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une durée de bruitage, positive et de quelques secondes"
)]
pub(super) fn samples(seconds: f64) -> usize {
    (seconds.max(0.0) * HZ).round() as usize
}

/// L'instant, en secondes, de l'échantillon `index`.
#[expect(
    clippy::cast_precision_loss,
    reason = "quelques centaines de milliers d'échantillons, loin de 2^52"
)]
pub(super) fn time(index: usize) -> f64 {
    index as f64 / HZ
}

/// `a` à `b` selon `s`, de 0 à 1.
pub(super) fn lerp(a: f64, b: f64, s: f64) -> f64 {
    a + (b - a) * s
}

/// Une montée en S de 0 à 1 quand `x` va de 0 à 1, plate au-delà.
pub(super) fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Une attaque en quart de sinus sur `attack` secondes, puis une
/// décroissance exponentielle de constante `decay`.
pub(super) fn strike(t: f64, attack: f64, decay: f64) -> f64 {
    if t < attack {
        (0.5 * PI * t / attack).sin()
    } else {
        (-(t - attack) / decay).exp()
    }
}

/// Une saturation douce, qui garde l'unité à l'unité : `drive` à 1 la
/// laisse presque droite, à 3 elle arrondit franchement les crêtes.
pub(super) fn drive(x: f64, drive: f64) -> f64 {
    (x * drive).tanh() / drive.tanh()
}

/// Un bruit blanc à graine (xorshift64*), et ses dérivés filtrés.
#[derive(Debug, Clone)]
pub(super) struct Noise {
    state: u64,
    brown: f64,
}

impl Noise {
    /// Le bruit que `seed` sème ; zéro est remplacé, xorshift y resterait.
    pub(super) fn new(seed: u64) -> Self {
        Self {
            state: seed.max(1),
            brown: 0.0,
        }
    }

    /// Un nombre de 0 à 1, exclu.
    #[expect(
        clippy::cast_precision_loss,
        reason = "53 bits, la mantisse d'un f64 exactement"
    )]
    pub(super) fn unit(&mut self) -> f64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        let drawn = self.state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        (drawn >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Un échantillon de bruit blanc, de -1 à 1.
    pub(super) fn white(&mut self) -> f64 {
        2.0 * self.unit() - 1.0
    }

    /// Un échantillon de bruit brun : le blanc intégré, avec une fuite qui
    /// le garde centré. Son énergie tombe de 6 dB par octave.
    pub(super) fn brown(&mut self) -> f64 {
        self.brown = (self.brown + 0.05 * self.white()) * 0.995;
        self.brown * 3.0
    }
}

/// La forme d'un [`Biquad`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// Passe-bas.
    Low,
    /// Passe-haut.
    High,
    /// Passe-bande, gain unité au centre.
    Band,
}

/// Un filtre du second ordre (Robert Bristow-Johnson), en forme
/// transposée directe II : ses coefficients se changent en cours de route
/// sans claquer, ce que demandent les balayages.
#[derive(Debug, Clone)]
pub(super) struct Biquad {
    shape: Shape,
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    /// Le filtre `shape` accordé sur `hz`, de facteur de qualité `q`.
    pub(super) fn new(shape: Shape, hz: f64, q: f64) -> Self {
        let mut filter = Self {
            shape,
            b: [1.0, 0.0, 0.0],
            a: [0.0, 0.0],
            z: [0.0, 0.0],
        };
        filter.tune(hz, q);
        filter
    }

    /// Le filtre réaccordé sur `hz` et `q`, son état gardé.
    pub(super) fn tune(&mut self, hz: f64, q: f64) {
        let w = TAU * hz.clamp(10.0, 0.45 * HZ) / HZ;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * q.max(0.05));
        let a0 = 1.0 + alpha;
        let b = match self.shape {
            Shape::Low => [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            Shape::High => [
                f64::midpoint(1.0, cos),
                -(1.0 + cos),
                f64::midpoint(1.0, cos),
            ],
            Shape::Band => [alpha, 0.0, -alpha],
        };
        self.b = b.map(|coefficient| coefficient / a0);
        self.a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
    }

    /// L'échantillon `x` filtré.
    pub(super) fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Un oscillateur à phase accumulée : sa fréquence change à chaque
/// échantillon sans saut de phase, ce que demandent les glissements.
#[derive(Debug, Clone, Default)]
pub(super) struct Phase(f64);

impl Phase {
    /// La phase, de 0 à 1, après un pas à `hz`.
    pub(super) fn step(&mut self, hz: f64) -> f64 {
        self.0 = (self.0 + hz / HZ).fract();
        self.0
    }

    /// Un sinus à `hz`.
    pub(super) fn sine(&mut self, hz: f64) -> f64 {
        (TAU * self.step(hz)).sin()
    }

    /// Une dent de scie à `hz`, ses sauts adoucis (polyBLEP) pour ne pas
    /// replier d'aigus parasites.
    pub(super) fn saw(&mut self, hz: f64) -> f64 {
        let dt = (hz / HZ).clamp(1e-6, 0.5);
        let p = self.step(hz);
        let blep = if p < dt {
            let x = p / dt;
            x + x - x * x - 1.0
        } else if p > 1.0 - dt {
            let x = (p - 1.0) / dt;
            x * x + x + x + 1.0
        } else {
            0.0
        };
        2.0 * p - 1.0 - blep
    }
}

/// La valeur de `values` la plus proche de la place `s`, de 0 à 1 : une
/// gamme de hauteurs ou de rapports, parcourue par les variantes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "un indice de quelques valeurs, borné par la longueur"
)]
pub(super) fn among<const N: usize>(s: f64, values: [f64; N]) -> f64 {
    let index = (s.clamp(0.0, 1.0) * (N.saturating_sub(1)) as f64).round() as usize;
    values.get(index).copied().unwrap_or_default()
}
