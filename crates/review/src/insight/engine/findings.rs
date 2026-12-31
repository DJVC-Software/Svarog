//! Les constats (SV-436, SV-457) : pour chaque facteur et chaque niveau,
//! les posts qui l'ont contre ceux qui ne l'ont pas, sur tous les réseaux,
//! puis par réseau, par niche, et par réseau dans une niche quand l'un de
//! ces deux parents est retenu. Chaque écart testé s'inscrit au registre
//! des fausses découvertes ; un constat est un écart que le registre
//! retient et qui dépasse 15 %.

use std::collections::BTreeMap;

use super::evidence::{Ratio, ratio};
use super::fdr::Ledger;
use super::sample::{Sample, Trait};
use super::scope::{self, Scope};
use super::sides::{levels, sides};
use super::stats::seed;
use super::verdict::{Spread, Word, spread, word};

/// Un écart testé.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Finding {
    pub scope: Scope,
    pub found: Trait,
    pub ratio: Ratio,
    /// Les posts qui ont le niveau, et ceux qui ne l'ont pas.
    pub with: usize,
    pub without: usize,
    /// Ce que font 8 fois sur 10 les posts qui ont le niveau.
    pub spread: Spread,
    /// Son mot, une fois le registre jugé.
    pub word: Option<Word>,
}

/// Un écart et sa place au registre.
#[derive(Clone, Debug)]
pub(crate) struct Tested {
    pub finding: Finding,
    pub place: usize,
}

/// Teste les écarts de `samples` et les inscrit à `ledger` : les grands
/// découpages d'abord, puis chaque réseau dans une niche dont un parent
/// est retenu par ce que le registre sait déjà.
pub(crate) fn test(samples: &[Sample], ledger: &mut Ledger) -> Vec<Tested> {
    let mut tester = Tester {
        samples,
        ledger,
        places: BTreeMap::new(),
        seen: BTreeMap::new(),
        tested: Vec::new(),
    };
    for scope in scope::broad(samples) {
        tester.scope(&scope, None);
    }
    let early = tester.ledger.verdicts();
    for scope in scope::nested(samples) {
        tester.scope(&scope, Some(&early));
    }
    tester.tested
}

/// Les constats retenus selon `verdicts`, puis les pistes : les écarts
/// d'au moins 15 % que le registre ne retient pas mais qui ont leur mot.
/// Chaque liste va du plus fort au plus faible.
pub(crate) fn settle(tested: Vec<Tested>, verdicts: &[bool]) -> (Vec<Finding>, Vec<Finding>) {
    let (mut kept, mut leads) = (Vec::new(), Vec::new());
    for Tested { mut finding, place } in tested {
        if !finding.ratio.meaningful() {
            continue;
        }
        // Retenu par le registre, et au moins « probable » : un constat
        // ne se dit jamais d'un seul mot plus faible.
        let strong = word(&finding.ratio, true).filter(|said| *said >= Word::Likely);
        let retained = verdicts.get(place).copied().unwrap_or(false) && strong.is_some();
        finding.word = word(&finding.ratio, retained);
        match (retained, finding.word) {
            (true, _) => kept.push(finding),
            (false, Some(_)) => leads.push(finding),
            (false, None) => {}
        }
    }
    for list in [&mut kept, &mut leads] {
        list.sort_by(|a, b| {
            let strength = |f: &Finding| f.ratio.effect.ln().abs();
            strength(b)
                .total_cmp(&strength(a))
                .then_with(|| b.with.cmp(&a.with))
        });
    }
    (kept, leads)
}

/// Les écarts facteur par facteur décrivent : leur mot ne dépasse pas
/// « probable ». « Solide » est réservé à l'effet démêlé (SV-458), qui
/// tient compte des autres facteurs.
pub(crate) fn described(findings: &mut [Finding], leads: &mut [Finding]) {
    for finding in findings.iter_mut().chain(leads) {
        finding.word = finding.word.map(|word| word.min(Word::Likely));
    }
}

struct Tester<'a> {
    samples: &'a [Sample],
    ledger: &'a mut Ledger,
    /// La place au registre de chaque niveau de chaque découpage testé.
    places: BTreeMap<(Scope, Trait), usize>,
    /// La place de chaque écart, par les posts qu'il compare.
    seen: BTreeMap<(Trait, u64), usize>,
    tested: Vec<Tested>,
}

impl Tester<'_> {
    /// Teste chaque niveau de `scope` ; un découpage à parents seulement
    /// là où l'un d'eux est retenu par `early`.
    fn scope(&mut self, scope: &Scope, early: Option<&[bool]>) {
        let inside: Vec<&Sample> = self
            .samples
            .iter()
            .filter(|sample| sample.relative.is_some() && scope.holds(sample))
            .collect();
        for level in levels(&inside) {
            let open = early.is_none_or(|early| {
                self.parents(scope, &level)
                    .iter()
                    .any(|parent| early.get(*parent).copied().unwrap_or(false))
            });
            if open {
                self.compare(scope, &inside, level);
            }
        }
    }

    /// Les places au registre des parents de `level` dans `scope`.
    fn parents(&self, scope: &Scope, level: &Trait) -> Vec<usize> {
        scope
            .parents()
            .into_iter()
            .filter_map(|parent| self.places.get(&(parent, level.clone())).copied())
            .collect()
    }

    /// Teste `level` dans `scope`. Un découpage qui garde exactement les
    /// mêmes posts qu'un découpage déjà testé (un compte seul sur son
    /// réseau, une niche sur un seul réseau) ne refait pas le test : il
    /// prend sa place.
    fn compare(&mut self, scope: &Scope, inside: &[&Sample], level: Trait) {
        let Some(found) = sides(inside, &level) else {
            return;
        };
        let identity = (level.clone(), found.posts);
        if let Some(place) = self.seen.get(&identity).copied() {
            self.places.insert((scope.clone(), level), place);
            return;
        }
        let named = format!("{scope:?}{:?}{}", level.factor, level.level);
        let (Some(ratio), Some(spread)) = (
            ratio(&found.with, &found.without, seed(&named)),
            spread(&found.with),
        ) else {
            return;
        };
        let parents = self.parents(scope, &level);
        let place = self.ledger.test(ratio.p, parents);
        self.seen.insert(identity, place);
        self.places.insert((scope.clone(), level.clone()), place);
        let finding = Finding {
            scope: scope.clone(),
            found: level,
            ratio,
            with: found.with.len(),
            without: found.without.len(),
            spread,
            word: None,
        };
        self.tested.push(Tested { finding, place });
    }
}
