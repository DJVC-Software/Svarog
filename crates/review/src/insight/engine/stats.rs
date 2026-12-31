//! Les statistiques de base du moteur (SV-436, SV-457) : la médiane, la
//! graine d'une comparaison et le tirage avec remise.
//!
//! **Déterministe** : le tirage suit un générateur `SplitMix64` semé par
//! ce qu'on compare. Deux analyses des mêmes posts disent la même chose,
//! et les épreuves peuvent l'asserter.

/// La médiane de `values` ; rien s'il n'y en a pas.
pub(crate) fn median(values: &[f64]) -> Option<f64> {
    middle(&mut values.to_vec())
}

/// La médiane de `values`, qu'elle réordonne : le bootstrap en calcule des
/// milliers sans rien copier.
pub(crate) fn middle(values: &mut [f64]) -> Option<f64> {
    let (len, middle) = (values.len(), values.len() / 2);
    let last = len.checked_sub(1)?;
    // Une sélection, pas un tri.
    let (lower, high, _) = values.select_nth_unstable_by(middle.min(last), f64::total_cmp);
    let high = *high;
    if len.is_multiple_of(2) {
        let low = lower.iter().copied().max_by(f64::total_cmp)?;
        Some(f64::midpoint(low, high))
    } else {
        Some(high)
    }
}

/// Une graine tirée d'un texte (FNV-1a) : la même comparaison tire
/// toujours les mêmes nombres.
pub(crate) fn seed(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `values` tirées avec remise dans `into`, autant qu'il y en a.
pub(crate) fn resample(values: &[f64], rng: &mut SplitMix, into: &mut Vec<f64>) {
    into.clear();
    let len = values.len() as u64;
    for _ in 0..values.len() {
        let pick = usize::try_from(rng.next() % len).ok();
        if let Some(value) = pick.and_then(|pick| values.get(pick)) {
            into.push(*value);
        }
    }
}

/// Le générateur `SplitMix64` (Steele, Lea et Flood, 2014).
pub(crate) struct SplitMix(pub u64);

impl SplitMix {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "un nombre de valeurs tient dans un f64"
)]
pub(super) const fn as_f64(value: usize) -> f64 {
    value as f64
}
