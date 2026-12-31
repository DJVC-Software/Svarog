//! Les colonnes du modèle au-delà des facteurs (SV-458) : le mois, qui
//! absorbe la dérive des algorithmes ; les écarts des groupes, niche,
//! réseau et compte, rétrécis vers le commun (mise en commun partielle) ;
//! les interactions déclarées, réseau × durée et réseau × créneau.
//!
//! **Pourquoi le réseau n'a d'écart propre que sur la durée et le
//! créneau** : un écart de réseau sur un niveau, c'est une interaction
//! réseau × facteur. La recherche (`recherche-moteur-2026.md` § 1.3) ne les
//! admet que déclarées d'avance, plus pénalisées et au-delà d'un effectif ;
//! les autres facteurs varient d'un compte ou d'une niche à l'autre, et
//! un compte vit sur un réseau.

use std::collections::BTreeMap;

use super::design::{Class, Design, Role, Tier};
use crate::buffer::paris;
use crate::insight::engine::sample::{Factor, Sample, Trait};
use crate::insight::engine::sides::PROOF;

/// Les interactions déclarées, et rien d'autre : jamais une interaction
/// trouvée en cherchant.
const CROSSES: [Factor; 2] = [Factor::Duration, Factor::Slot];
/// Les posts qu'il faut au modèle pour qu'une interaction s'ouvre…
const CROSS_POSTS: usize = 60;
/// … et à chacun d'au moins deux réseaux.
const CROSS_NETWORK: usize = 20;
/// Les colonnes au plus : les écarts de niveau par groupe, ajoutés en
/// dernier, s'arrêtent là.
const CAP: usize = 200;

/// Un mois calendaire, à Paris, par colonne.
pub(crate) fn period(design: &mut Design, modeled: &[&Sample]) {
    let mut months: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (at, sample) in modeled.iter().enumerate() {
        let civil = paris::to_paris(sample.at);
        let month = format!("{}-{:02}", civil.year, civil.month);
        months.entry(month).or_default().push(at);
    }
    if months.len() < 2 {
        return;
    }
    for (month, members) in months {
        design.add(Class::Period, Role::Month(month), members);
    }
}

/// Les écarts des groupes sur tout, les interactions déclarées, puis les
/// écarts des groupes sur chaque niveau. Un groupe qui garde les mêmes
/// posts qu'une colonne déjà posée (un compte seul sur son réseau) ne
/// s'ajoute pas.
pub(crate) fn pool(design: &mut Design, modeled: &[&Sample]) {
    for tier in [Tier::Niche, Tier::Network, Tier::Account] {
        for (group, members) in groups(modeled, tier) {
            let role = Role::Group {
                tier,
                group,
                of: None,
            };
            design.add(Class::Pool(tier), role, members);
        }
    }
    crosses(design, modeled);
    for tier in [Tier::Niche, Tier::Account] {
        slopes(design, modeled, tier);
    }
}

/// Les groupes de `tier` et leurs posts ; rien s'il n'y en a qu'un.
pub(crate) fn groups(modeled: &[&Sample], tier: Tier) -> BTreeMap<String, Vec<usize>> {
    let mut found: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (at, sample) in modeled.iter().enumerate() {
        let group = match tier {
            Tier::Niche => sample.niche.clone(),
            Tier::Network => Some(sample.network.clone()),
            Tier::Account => Some(sample.account.clone()),
        };
        if let Some(group) = group {
            found.entry(group).or_default().push(at);
        }
    }
    if found.len() < 2 {
        found.clear();
    }
    found
}

/// Réseau × durée et réseau × créneau, dès [`CROSS_POSTS`] posts dont
/// [`CROSS_NETWORK`] sur au moins deux réseaux.
fn crosses(design: &mut Design, modeled: &[&Sample]) {
    let networks: BTreeMap<String, Vec<usize>> = groups(modeled, Tier::Network)
        .into_iter()
        .filter(|(_, members)| members.len() >= CROSS_NETWORK)
        .collect();
    if modeled.len() < CROSS_POSTS || networks.len() < 2 {
        return;
    }
    for factor in CROSSES {
        for (network, members) in &networks {
            let knowing = members.iter().filter(|m| modeled[**m].knows(factor));
            let knowing: Vec<usize> = knowing.copied().collect();
            for (of, inside) in levels_within(design, modeled, factor, &knowing) {
                let role = Role::Cross {
                    network: network.clone(),
                    of,
                };
                design.add(Class::Cross(factor), role, inside);
            }
        }
    }
}

/// L'écart de chaque groupe de `tier` sur chaque niveau d'un facteur à
/// un seul niveau par post, tant que la matrice a de la place.
fn slopes(design: &mut Design, modeled: &[&Sample], tier: Tier) {
    for (group, members) in groups(modeled, tier) {
        for factor in super::design::FACTORS.into_iter().filter(|f| !f.many()) {
            let knowing: Vec<usize> = members
                .iter()
                .copied()
                .filter(|m| modeled[*m].knows(factor))
                .collect();
            for (of, inside) in levels_within(design, modeled, factor, &knowing) {
                if design.columns.len() >= CAP {
                    return;
                }
                let role = Role::Group {
                    tier,
                    group: group.clone(),
                    of: Some(of),
                };
                design.add(Class::Pool(tier), role, inside);
            }
        }
    }
}

/// Les niveaux de `factor` qui ont leur colonne, et parmi `knowing` les
/// posts qui les portent, s'il y en a au moins [`PROOF`] de chaque côté.
fn levels_within(
    design: &Design,
    modeled: &[&Sample],
    factor: Factor,
    knowing: &[usize],
) -> Vec<(Trait, Vec<usize>)> {
    let levels = design
        .columns
        .iter()
        .filter_map(|column| match &column.role {
            Role::Level(found) if found.factor == factor => Some(found.clone()),
            _ => None,
        });
    levels
        .filter_map(|found| {
            let inside: Vec<usize> = knowing
                .iter()
                .copied()
                .filter(|m| modeled[*m].has(factor, &found.level))
                .collect();
            let enough = inside.len() >= PROOF && knowing.len() - inside.len() >= PROOF;
            enough.then_some((found, inside))
        })
        .collect()
}
