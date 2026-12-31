//! « Quoi essayer ensuite » (SV-462) : un Thompson « top-two » (Russo
//! 2016) sur les effets démêlés du modèle (SV-458).
//!
//! Pour chaque facteur qu'un créateur peut décider, chaque niveau qui a
//! son effet tire une valeur dans sa loi a posteriori, normale en log,
//! centrée sur `ln(effet)`, d'écart type lu dans son intervalle à 95 % : le
//! meilleur tirage est le **meneur**. Puis on retire jusqu'à ce qu'un
//! autre niveau gagne : le **challenger**. La paire qui sort le plus
//! souvent sur 2 000 tours est l'essai qui apprendrait le plus sur le
//! meilleur niveau du facteur : top-two cherche à **identifier** le
//! meilleur, pas à jouer le meilleur connu. Le tirage est semé par le
//! jour de l'analyse : la même proposition toute la journée.
//!
//! Les facteurs se rangent par ce qu'un essai apprendrait : la chance,
//! a posteriori, que les deux niveaux s'écartent d'au moins 15 % (le seuil
//! des constats). Une paire déjà tranchée (au moins « probable » d'un
//! côté) n'est pas proposée, ni une paire qui a moins de 2 chances sur 10
//! de s'écarter de 15 % : un essai n'y apprendrait presque rien, pour des
//! dizaines de posts.

use std::collections::BTreeMap;

use super::super::evidence::Z95;
use super::super::findings::Finding;
use super::super::ranks::erfc;
use super::super::sample::Factor;
use super::super::stats::{SplitMix, as_f64};

/// Les tours de Thompson par facteur.
const ROUNDS: usize = 2_000;
/// Les retirages pour trouver un challenger, au plus.
const RETRIES: usize = 50;
/// Les essais proposés, au plus.
pub(crate) const PROPOSED: usize = 3;
/// Au-delà, la paire est déjà tranchée.
const SETTLED: f64 = 0.90;
/// En deçà, un essai a trop peu de chances de trouver un écart qui
/// compte pour valoir ses posts.
const WORTH: f64 = 0.20;
/// L'écart qui compte, en log : 15 %.
const MEANINGFUL: f64 = 0.139_761_942_375;

/// Un essai proposé.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Proposal {
    pub factor: Factor,
    /// Le meneur, puis le challenger.
    pub levels: [String; 2],
    /// La chance aujourd'hui que le meneur fasse mieux.
    pub ahead: f64,
    /// La chance que les deux s'écartent d'au moins 15 %.
    pub apart: f64,
    /// La part des tours qui ont tiré cette paire.
    pub share: f64,
}

/// Un niveau et sa loi a posteriori, en log.
struct Belief<'a> {
    level: &'a str,
    mean: f64,
    sd: f64,
}

/// Au plus [`PROPOSED`] essais, d'après les effets démêlés `estimates`,
/// semés par `seed`.
pub(crate) fn propose(estimates: &[Finding], seed: u64) -> Vec<Proposal> {
    let mut factors: BTreeMap<Factor, Vec<Belief<'_>>> = BTreeMap::new();
    let everywhere = |f: &&Finding| f.scope.network.is_none() && f.scope.niche.is_none();
    let wanted = estimates
        .iter()
        .filter(everywhere)
        .filter(|f| decidable(f.found.factor));
    for finding in wanted {
        let ratio = &finding.ratio;
        let sd = (ratio.high.ln() - ratio.low.ln()) / (2.0 * Z95);
        if sd.is_finite() && sd > 0.0 {
            factors
                .entry(finding.found.factor)
                .or_default()
                .push(Belief {
                    level: &finding.found.level,
                    mean: ratio.effect.ln(),
                    sd,
                });
        }
    }
    let mut rng = SplitMix(seed);
    let mut proposed: Vec<Proposal> = factors
        .into_iter()
        .filter(|(_, beliefs)| beliefs.len() >= 2)
        .filter_map(|(factor, beliefs)| pair(factor, &beliefs, &mut rng))
        .filter(|p| p.ahead < SETTLED && p.apart >= WORTH)
        .collect();
    proposed.sort_by(|a, b| b.apart.total_cmp(&a.apart).then(a.factor.cmp(&b.factor)));
    proposed.truncate(PROPOSED);
    proposed
}

/// Vrai pour un facteur que le créateur décide, un niveau à la fois :
/// ni ce que les spectateurs ont fait, ni un mot ou un hashtag, ni la
/// série.
pub(crate) fn decidable(factor: Factor) -> bool {
    !factor.outcome() && !factor.many() && factor != Factor::Series
}

/// La paire top-two la plus tirée de `beliefs`.
fn pair(factor: Factor, beliefs: &[Belief<'_>], rng: &mut SplitMix) -> Option<Proposal> {
    let mut counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for _ in 0..ROUNDS {
        let leader = best(beliefs, rng);
        let challenger = (0..RETRIES)
            .map(|_| best(beliefs, rng))
            .find(|drawn| *drawn != leader);
        if let Some(challenger) = challenger {
            *counts.entry((leader, challenger)).or_default() += 1;
        }
    }
    let mut pairs: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for ((a, b), count) in counts {
        *pairs.entry((a.min(b), a.max(b))).or_default() += count;
    }
    let ((a, b), count) = pairs
        .into_iter()
        .max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(&x.0)))?;
    let (first, second) = (beliefs.get(a)?, beliefs.get(b)?);
    let (lead, chase) = if first.mean >= second.mean {
        (first, second)
    } else {
        (second, first)
    };
    let gap = lead.mean - chase.mean;
    let sd = lead.sd.hypot(chase.sd);
    Some(Proposal {
        factor,
        levels: [lead.level.to_owned(), chase.level.to_owned()],
        ahead: above(gap / sd),
        apart: above((gap - MEANINGFUL) / sd) + above((-gap - MEANINGFUL) / sd),
        share: as_f64(count) / as_f64(ROUNDS),
    })
}

/// Le niveau au meilleur tirage.
fn best(beliefs: &[Belief<'_>], rng: &mut SplitMix) -> usize {
    beliefs
        .iter()
        .map(|b| b.mean + b.sd * normal(rng))
        .enumerate()
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .map_or(0, |(rank, _)| rank)
}

/// `Φ(z)`.
fn above(z: f64) -> f64 {
    0.5 * erfc(-z / std::f64::consts::SQRT_2)
}

/// Un tirage normal centré réduit (Box-Muller).
fn normal(rng: &mut SplitMix) -> f64 {
    let unit = |rng: &mut SplitMix| {
        #[expect(clippy::cast_precision_loss, reason = "53 bits suffisent")]
        let value = ((rng.next() >> 11) as f64 + 0.5) / (1_u64 << 53) as f64;
        value
    };
    let (u, v) = (unit(rng), unit(rng));
    (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
}
