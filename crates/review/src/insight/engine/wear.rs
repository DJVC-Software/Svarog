//! L'usure d'un format, d'une accroche ou d'une série (SV-461) : un niveau
//! répété de près finit-il par rendre moins ? Pour chaque post qui porte le
//! niveau, son **rang de répétition récente** est le nombre de posts du
//! même compte qui le portaient dans les 30 jours d'avant ; l'effet est
//! `exp` de la pente de `ln(vues à J+7 ÷ ordinaire)` selon ce rang, ce que
//! coûte, ou rapporte, une répétition rapprochée de plus.
//!
//! L'ordinaire est la médiane des vues à J+7 du compte **dans son régime**
//! (`regime.rs`), fixe, et non la médiane glissante de la performance
//! relative : un format qui s'use tire celle-ci vers le bas juste après
//! lui, et les autres formats, moins répétés à ce moment-là, paraîtraient
//! s'user à leur tour.
//!
//! **Garde-fou contre la régression vers la moyenne** : un format est
//! souvent adopté après un succès, et ses posts suivants retombent
//! d'eux-mêmes. Le post qui a lancé le niveau sur un compte n'entre pas au
//! calcul, et il faut au moins [`REPEATS`] répétitions. Chaque pente testée
//! s'inscrit au registre des fausses découvertes, avec les écarts ; « s'use »
//! ne se dit que d'une pente retenue et au moins « probable ».

mod slope;

use std::collections::{BTreeMap, BTreeSet};

use super::evidence::Ratio;
use super::fdr::Ledger;
use super::regime::Shift;
use super::sample::{Factor, Sample, Trait};
use super::scope::{self, Scope};
use super::stats::{as_f64, median, seed};
use super::verdict::{Word, word};
use slope::Point;

/// Les facteurs qui s'usent : ce qu'on choisit de refaire.
const FACTORS: [Factor; 3] = [Factor::Format, Factor::Hook, Factor::Series];
/// La mémoire d'une répétition : 30 jours.
const MEMORY: i64 = 30 * 86_400;
/// Au-delà, un rang de plus ne dit plus rien de neuf.
const CAP: f64 = 8.0;
/// Les répétitions qu'il faut, le post de lancement exclu.
const REPEATS: usize = 6;
/// Trois répétitions doivent coûter au moins 15 % pour qu'on en parle.
const MEANINGFUL: f64 = 1.0 / 1.15;

/// Une usure testée.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wear {
    pub scope: Scope,
    pub found: Trait,
    /// L'effet d'une répétition rapprochée de plus.
    pub ratio: Ratio,
    /// Les répétitions comptées.
    pub posts: usize,
    pub word: Option<Word>,
    /// Retenue par le registre, et au moins « probable » : le niveau s'use.
    pub holds: bool,
}

/// Une usure testée et sa place au registre.
#[derive(Clone, Debug)]
pub(crate) struct Worn {
    wear: Wear,
    place: usize,
}

/// Teste l'usure de chaque niveau qui s'use, tous réseaux puis par réseau,
/// et l'inscrit à `ledger`. Un découpage qui garde les mêmes posts qu'un
/// autre ne refait pas le test.
pub(crate) fn test(samples: &[Sample], shifts: &[Shift], ledger: &mut Ledger) -> Vec<Worn> {
    let ordinary = ordinaries(samples, shifts);
    let scopes = scope::broad(samples)
        .into_iter()
        .filter(|s| s.niche.is_none());
    let mut seen = BTreeSet::new();
    let mut worn = Vec::new();
    for scope in scopes {
        for found in levels(samples, &scope) {
            let (points, keys) = points((samples, &ordinary), &scope, &found);
            let ranks: BTreeSet<u64> = points.iter().map(|(x, _)| x.to_bits()).collect();
            if points.len() < REPEATS || ranks.len() < 3 || !seen.insert((found.clone(), keys)) {
                continue;
            }
            let named = format!("usure{scope:?}{:?}{}", found.factor, found.level);
            let Some(ratio) = slope::evidence(&points, seed(&named)) else {
                continue;
            };
            let place = ledger.test(ratio.p, Vec::new());
            let wear = Wear {
                scope: scope.clone(),
                found,
                ratio,
                posts: points.len(),
                word: None,
                holds: false,
            };
            worn.push(Worn { wear, place });
        }
    }
    worn
}

/// Les niveaux qui s'usent, retenus par `verdicts` d'abord, puis les
/// pistes ; ni un niveau qui ne baisse pas, ni une baisse trop faible ou
/// sans mot. Les plus fortes d'abord.
pub(crate) fn settle(worn: Vec<Worn>, verdicts: &[bool]) -> Vec<Wear> {
    let mut kept: Vec<Wear> = worn
        .into_iter()
        .filter(|worn| worn.wear.ratio.effect.powi(3) <= MEANINGFUL)
        .filter_map(|Worn { mut wear, place }| {
            let strong = word(&wear.ratio, true).filter(|said| *said >= Word::Likely);
            wear.holds = verdicts.get(place).copied().unwrap_or(false) && strong.is_some();
            wear.word = word(&wear.ratio, wear.holds);
            wear.word.map(|_| wear)
        })
        .collect();
    kept.sort_by(|a, b| {
        b.holds
            .cmp(&a.holds)
            .then(a.ratio.effect.total_cmp(&b.ratio.effect))
    });
    kept
}

/// Les niveaux des facteurs qui s'usent dans `scope`.
fn levels(samples: &[Sample], scope: &Scope) -> BTreeSet<Trait> {
    samples
        .iter()
        .filter(|sample| scope.holds(sample))
        .flat_map(|sample| &sample.traits)
        .filter(|found| FACTORS.contains(&found.factor))
        .cloned()
        .collect()
}

/// L'ordinaire de chaque post qui a ses vues à J+7 : la médiane de celles
/// des posts de son compte dans le même régime. Seulement pour les posts
/// dont les 30 jours d'avant sont connus : plus tôt, l'histoire du compte
/// commence, et le rang de répétition, compté sur moins de jours, serait
/// faussement bas.
fn ordinaries<'a>(samples: &'a [Sample], shifts: &[Shift]) -> BTreeMap<&'a str, f64> {
    let mut first: BTreeMap<&str, i64> = BTreeMap::new();
    for sample in samples {
        let at = first.entry(&sample.account).or_insert(sample.at);
        *at = (*at).min(sample.at);
    }
    let known = |sample: &Sample| {
        first
            .get(sample.account.as_str())
            .is_some_and(|at| sample.at >= at + MEMORY)
    };
    let regime = |sample: &Sample| {
        let starts = shifts
            .iter()
            .filter(|shift| shift.account == sample.account);
        starts
            .filter(|shift| shift.at <= sample.at)
            .map(|shift| shift.at)
            .max()
    };
    let mut views: BTreeMap<(&str, Option<i64>), Vec<f64>> = BTreeMap::new();
    for sample in samples {
        if let Some(week) = sample.week.filter(|week| *week > 0.0) {
            let key = (sample.account.as_str(), regime(sample));
            views.entry(key).or_default().push(week);
        }
    }
    samples
        .iter()
        .filter(|sample| known(sample))
        .filter_map(|sample| {
            let all = views.get(&(sample.account.as_str(), regime(sample)))?;
            Some((sample.key.as_str(), median(all)?))
        })
        .collect()
}

/// Les posts de `scope` qui répètent `found` : leur rang de répétition
/// récente et `ln` de leurs vues à J+7 rapportées à leur ordinaire, le
/// post de lancement de chaque compte exclu, comme ceux sans ordinaire ;
/// et la graine des posts comptés.
fn points(
    (samples, ordinary): (&[Sample], &BTreeMap<&str, f64>),
    scope: &Scope,
    found: &Trait,
) -> (Vec<Point>, u64) {
    let mut accounts: BTreeMap<&str, Vec<&Sample>> = BTreeMap::new();
    for sample in samples {
        if scope.holds(sample) && sample.has(found.factor, &found.level) {
            accounts.entry(&sample.account).or_default().push(sample);
        }
    }
    let (mut points, mut keys) = (Vec::new(), String::new());
    for posts in accounts.values_mut() {
        posts.sort_by_key(|sample| sample.at);
        for (place, post) in posts.iter().enumerate().skip(1) {
            let usual = ordinary
                .get(post.key.as_str())
                .filter(|usual| **usual > 0.0);
            let (Some(week), Some(usual)) = (post.week.filter(|week| *week > 0.0), usual) else {
                continue;
            };
            let recent = posts[..place]
                .iter()
                .filter(|before| before.at > post.at - MEMORY)
                .count();
            points.push((as_f64(recent).min(CAP), (week / usual).ln()));
            keys.push_str(&post.key);
        }
    }
    (points, seed(&keys))
}
