//! Le test de permutation d'un essai (SV-462 ; Bojinov et Shephard 2019) :
//! la p-valeur est la part des ordres que le tirage aurait pu donner qui
//! montrent un écart au moins aussi grand que celui vu.
//!
//! Chaque bloc a été tiré parmi deux ordres, ABBA ou BAAB (AB ou BA pour
//! une paire de Trial Reels) : l'autre ordre échange ses variantes. Les
//! blocs ont autant de posts A que B, l'écart des moyennes est donc
//! `Σ c_b / m`, `c_b` la somme des B moins celle des A du bloc ; changer
//! l'ordre d'un bloc change le signe de son `c_b`. Jusqu'à 12 blocs, les
//! `2^k` ordres sont tous comptés ; au-delà, 4 000 tirés par un
//! générateur semé, la p-valeur `(1 + au moins aussi grands) / (1 + 4 000)`
//! (Phipson et Smyth 2010) : jamais nulle, et juste.

use super::super::stats::{SplitMix, as_f64};

/// Les blocs comptés tous, au plus.
const EXACT: usize = 12;
/// Les ordres tirés au-delà.
const DRAWN: usize = 4_000;

/// La p-valeur bilatérale de « la variante ne change rien », d'après
/// l'écart `c_b` de chaque bloc ; 1 sans bloc.
pub(crate) fn p_value(contributions: &[f64], seed: u64) -> f64 {
    if contributions.is_empty() {
        return 1.0;
    }
    let observed = contributions.iter().sum::<f64>().abs();
    // Un écart égal à la précision près compte comme aussi grand.
    let reach = observed - 1e-9 * (1.0 + observed);
    let total = |flips: u64| -> f64 {
        contributions
            .iter()
            .enumerate()
            .map(|(rank, c)| {
                if flips >> (rank % 64) & 1 == 1 {
                    -c
                } else {
                    *c
                }
            })
            .sum::<f64>()
            .abs()
    };
    if contributions.len() <= EXACT {
        let all = 1_u64 << contributions.len();
        let over = (0..all).filter(|flips| total(*flips) >= reach).count();
        return as_f64(over) / as_f64(usize::try_from(all).unwrap_or(usize::MAX));
    }
    let mut rng = SplitMix(seed);
    let over = (0..DRAWN)
        .filter(|_| drawn(contributions, &mut rng) >= reach)
        .count();
    as_f64(1 + over) / as_f64(1 + DRAWN)
}

/// L'écart d'un ordre tiré au hasard, bloc par bloc.
fn drawn(contributions: &[f64], rng: &mut SplitMix) -> f64 {
    let mut bits = 0_u64;
    let mut sum = 0.0;
    for (rank, c) in contributions.iter().enumerate() {
        if rank % 64 == 0 {
            bits = rng.next();
        }
        sum += if bits >> (rank % 64) & 1 == 1 { -c } else { *c };
    }
    sum.abs()
}
