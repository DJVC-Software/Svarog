//! Le plan d'un essai (SV-462) : l'ordre des variantes, tiré bloc par bloc
//! par un générateur semé, et les posts marqués au fil de leur
//! publication.
//!
//! **Pourquoi tirer l'ordre** : laissé à son envie, le créateur garde la
//! variante qu'il croit bonne pour le jour qu'il croit bon, et l'essai
//! mesure ses envies. Tiré, l'ordre ne dépend de rien de ce qui fait les
//! vues : c'est ce qui permet de dire « cause ». **Pourquoi des blocs
//! ABBA** : une dérive lente du compte (une saison, un public qui grandit)
//! tombe autant sur A que sur B dans chaque bloc de quatre, au lieu de
//! se faire passer pour un effet. Le générateur est semé par l'essai :
//! relu, le plan dit toujours le même ordre.

use std::collections::BTreeSet;

use super::super::sample::Sample;
use super::super::stats::SplitMix;
use super::{Arm, Kind, Plan, cuped};

impl Kind {
    /// Les posts d'un bloc.
    pub(crate) const fn size(self) -> usize {
        match self {
            Self::Order => 4,
            Self::Reels => 2,
        }
    }
}

impl Plan {
    /// Les posts prévus, les deux variantes ensemble.
    pub(crate) const fn planned(&self) -> usize {
        2 * self.per_arm
    }

    /// L'ordre de toutes les variantes prévues.
    pub(crate) fn order(&self) -> Vec<Arm> {
        let size = self.kind.size();
        let mut rng = SplitMix(self.seed);
        let mut arms = Vec::with_capacity(self.planned());
        for _ in 0..self.planned().div_ceil(size) {
            let (first, second) = if rng.next() & 1 == 0 {
                (Arm::A, Arm::B)
            } else {
                (Arm::B, Arm::A)
            };
            match self.kind {
                Kind::Order => arms.extend([first, second, second, first]),
                Kind::Reels => arms.extend([first, second]),
            }
        }
        arms.truncate(self.planned());
        arms
    }

    /// La variante du prochain post ; rien quand l'essai est complet.
    pub(crate) fn next(&self) -> Option<Arm> {
        self.order().get(self.posts.len()).copied()
    }
}

/// Marque, pour chaque essai de `plans`, les posts de son compte publiés
/// depuis sa déclaration, dans l'ordre de publication, jusqu'à ce qu'il
/// soit complet ; un post n'entre que dans un essai. Garde ce qu'on sait
/// de chaque post marqué dès qu'il a ses vues à J+7. Vrai si un essai a
/// changé.
pub(crate) fn follow(plans: &mut [Plan], samples: &[Sample]) -> bool {
    let mut taken: BTreeSet<String> = plans.iter().flat_map(|p| p.posts.clone()).collect();
    let mut published: Vec<&Sample> = samples.iter().collect();
    published.sort_by(|a, b| (a.at, &a.key).cmp(&(b.at, &b.key)));
    let mut changed = false;
    for plan in plans.iter_mut() {
        for sample in &published {
            if plan.posts.len() >= plan.planned() {
                break;
            }
            let fits = sample.account == plan.account && sample.at >= plan.declared;
            if fits && taken.insert(sample.key.clone()) {
                plan.posts.push(sample.key.clone());
                changed = true;
            }
        }
        changed |= keep(plan, &published);
    }
    changed
}

/// Garde `(x, y)` des posts marqués de `plan` qui viennent d'avoir leurs
/// vues à J+7 ; vrai si un s'est ajouté.
fn keep(plan: &mut Plan, published: &[&Sample]) -> bool {
    let mut changed = false;
    for sample in published {
        if plan.known.contains_key(&sample.key) || !plan.posts.contains(&sample.key) {
            continue;
        }
        if let Some((x, y)) = cuped::point(sample) {
            plan.known.insert(sample.key.clone(), [x, y]);
            changed = true;
        }
    }
    changed
}
