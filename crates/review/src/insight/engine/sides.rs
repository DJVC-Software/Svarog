//! Les deux côtés d'un écart (SV-436) : dans un découpage, les niveaux qui
//! valent d'être comparés, et pour chacun les posts qui l'ont contre ceux
//! qui ont un autre niveau du même facteur (ou ne l'ont pas, pour les
//! hashtags et les mots).

use std::collections::BTreeMap;

use super::sample::{Sample, Trait};
use super::stats::seed;

/// Les posts qu'il faut au moins de chaque côté.
pub(crate) const PROOF: usize = 5;
/// Les mots et hashtags les plus fréquents comparés par découpage : les
/// autres sont trop rares pour prouver quoi que ce soit.
const FREQUENT: usize = 40;

/// Les performances relatives de chaque côté d'un niveau, et ce qui dit
/// quels posts y sont.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sides {
    pub with: Vec<f64>,
    pub without: Vec<f64>,
    /// Les posts de chaque côté, en une graine : deux découpages qui
    /// gardent exactement les mêmes posts disent le même écart.
    pub posts: u64,
}

/// Les niveaux portés par au moins [`PROOF`] posts de `inside` ; pour
/// les mots et hashtags, les plus fréquents seulement.
pub(crate) fn levels(inside: &[&Sample]) -> Vec<Trait> {
    let mut counted: BTreeMap<&Trait, usize> = BTreeMap::new();
    for sample in inside {
        for found in &sample.traits {
            *counted.entry(found).or_default() += 1;
        }
    }
    let mut frequent: Vec<(&Trait, usize)> = counted
        .into_iter()
        .filter(|(_, count)| *count >= PROOF)
        .collect();
    frequent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut many = 0;
    frequent
        .into_iter()
        .filter(|(found, _)| {
            many += usize::from(found.factor.many());
            !found.factor.many() || many <= FREQUENT
        })
        .map(|(found, _)| found.clone())
        .collect()
}

/// Les deux côtés de `level` parmi `inside` ; rien si l'un a moins de
/// [`PROOF`] posts.
pub(crate) fn sides(inside: &[&Sample], level: &Trait) -> Option<Sides> {
    let factor = level.factor;
    let (mut with, mut without) = (Vec::new(), Vec::new());
    let mut keys = String::new();
    for sample in inside {
        let Some(relative) = sample.relative else {
            continue;
        };
        let mark = if sample.has(factor, &level.level) {
            with.push(relative);
            '+'
        } else if factor.many() || sample.knows(factor) {
            without.push(relative);
            '-'
        } else {
            continue;
        };
        keys.push_str(&sample.key);
        keys.push(mark);
    }
    if with.len() < PROOF || without.len() < PROOF {
        return None;
    }
    Some(Sides {
        with,
        without,
        posts: seed(&keys),
    })
}
