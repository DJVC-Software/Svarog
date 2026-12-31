//! L'accroche croisée avec la part restée après elle (SV-460) : pour
//! chaque étiquette d'accroche (SV-438) et chaque trait de l'ouverture du
//! montage (texte, parole, coupe avant 3 s), les posts qui l'ont contre
//! ceux qui ont un autre niveau, sur leur part restée rapportée à
//! l'ordinaire de leur compte. Tous réseaux, puis par réseau.
//!
//! Les règles sont celles des constats (SV-457) : 5 posts de chaque côté,
//! le rapport des médianes et ses intervalles d'un bootstrap semé, la
//! p-valeur du test des rangs, inscrite **au même registre** que les
//! autres écarts et jugée avec eux par Benjamini-Hochberg ; retenu s'il
//! passe, dépasse 15 % et est au moins « probable », jamais plus : un
//! écart décrit facteur par facteur.

use std::collections::{BTreeMap, BTreeSet};

use super::super::evidence::ratio;
use super::super::fdr::Ledger;
use super::super::findings::{self, Finding, Tested};
use super::super::sample::{Factor, Sample, Trait};
use super::super::scope::Scope;
use super::super::sides::PROOF;
use super::super::stats::seed;
use super::super::verdict::spread;

/// Ce que l'on croise avec la part restée.
const FACTORS: [Factor; 4] = [
    Factor::Hook,
    Factor::OpeningText,
    Factor::OpeningVoice,
    Factor::OpeningCut,
];

/// Les écarts de la part restée après l'accroche.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hooks {
    /// Retenus par le registre, les plus forts d'abord.
    pub kept: Vec<Finding>,
    /// Les pistes : au moins 15 %, assez probables, non retenues.
    pub leads: Vec<Finding>,
    /// Les écarts testés.
    pub tested: usize,
}

/// Teste les écarts de part restée de `samples` et les inscrit à
/// `ledger`.
pub(crate) fn test(samples: &[Sample], ledger: &mut Ledger) -> Vec<Tested> {
    let networks: BTreeSet<&str> = samples.iter().map(|s| s.network.as_str()).collect();
    let mut scopes = vec![Scope::default()];
    scopes.extend(networks.into_iter().map(|network| Scope {
        network: Some(network.to_owned()),
        niche: None,
    }));
    let mut seen = BTreeSet::new();
    let mut tested = Vec::new();
    for scope in scopes {
        let inside: Vec<&Sample> = samples
            .iter()
            .filter(|sample| sample.seen.held.is_some() && scope.holds(sample))
            .collect();
        for level in levels(&inside) {
            if let Some(found) = compare(&scope, &inside, level, &mut seen) {
                let place = ledger.test(found.ratio.p, Vec::new());
                tested.push(Tested {
                    finding: found,
                    place,
                });
            }
        }
    }
    tested
}

/// Les écarts retenus selon `verdicts`, et les pistes.
pub(crate) fn settle(tested: Vec<Tested>, verdicts: &[bool]) -> Hooks {
    let count = tested.len();
    let (mut kept, mut leads) = findings::settle(tested, verdicts);
    findings::described(&mut kept, &mut leads);
    Hooks {
        kept,
        leads,
        tested: count,
    }
}

/// Les niveaux des facteurs croisés portés par au moins [`PROOF`] posts.
fn levels(inside: &[&Sample]) -> Vec<Trait> {
    let mut counted: BTreeMap<&Trait, usize> = BTreeMap::new();
    for sample in inside {
        for found in &sample.traits {
            if FACTORS.contains(&found.factor) {
                *counted.entry(found).or_default() += 1;
            }
        }
    }
    counted
        .into_iter()
        .filter(|(_, count)| *count >= PROOF)
        .map(|(found, _)| found.clone())
        .collect()
}

/// L'écart de `level` dans `scope` ; rien si un côté a moins de
/// [`PROOF`] posts, ou si les mêmes posts ont déjà été comparés (un réseau
/// seul dans l'analyse).
fn compare(
    scope: &Scope,
    inside: &[&Sample],
    level: Trait,
    seen: &mut BTreeSet<(Trait, u64)>,
) -> Option<Finding> {
    let (mut with, mut without, mut keys) = (Vec::new(), Vec::new(), String::new());
    for sample in inside {
        let Some(held) = sample.seen.held else {
            continue;
        };
        if sample.has(level.factor, &level.level) {
            with.push(held);
        } else if sample.knows(level.factor) {
            without.push(held);
        } else {
            continue;
        }
        keys.push_str(&sample.key);
    }
    if with.len() < PROOF || without.len() < PROOF || !seen.insert((level.clone(), seed(&keys))) {
        return None;
    }
    let named = format!("accroche{scope:?}{:?}{}", level.factor, level.level);
    Some(Finding {
        scope: scope.clone(),
        ratio: ratio(&with, &without, seed(&named))?,
        with: with.len(),
        without: without.len(),
        spread: spread(&with)?,
        found: level,
        word: None,
    })
}
