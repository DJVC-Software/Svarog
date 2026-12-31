//! La rétention relative à la durée, et les trois premières secondes
//! (SV-460).
//!
//! **Le pourcentage vu se compare à durée égale.** Une vidéo courte est
//! mécaniquement vue plus loin : comparer des pourcentages bruts dirait
//! « fais court » à chaque fois (Wu, Rizoiu et Xie 2018 ; `YouTube` compare
//! lui-même à la « rétention typique » des vidéos de durée semblable). Chaque
//! post est rapporté à ce que son compte fait à sa durée ([`curve`]).
//!
//! **La part restée après l'accroche** (« a choisi de regarder » des
//! Shorts, 1 − taux de saut d'Instagram, rétention à 3 s) se rapporte à
//! l'ordinaire du compte pour la même mesure : les mesures des réseaux ne
//! se comparent pas entre elles, un écart à son propre ordinaire si. Elle
//! est ensuite croisée avec l'accroche et l'ouverture du montage
//! ([`hook`]).
//!
//! Ni l'une ni l'autre n'a de seuil : les réseaux n'en publient pas, les
//! niveaux disent « moins », « comme » ou « plus que d'ordinaire ».

mod curve;
mod hook;

use std::collections::BTreeMap;

use super::relative::FLOOR;
use super::sample::{Factor, Sample, Trait};
use super::stats::median;

pub(crate) use curve::CURVE;
pub(crate) use hook::{Hooks, settle, test};

/// L'écart à l'ordinaire à partir duquel un niveau dit « moins » ou
/// « plus » : celui des constats (§3.1 de `moteur.md`), pour qu'un niveau
/// ne dise pas un écart qu'un constat jugerait trop petit.
const APART: f64 = 1.15;

/// Ce que mesure la part restée après l'accroche, selon le réseau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Measure {
    /// « A choisi de regarder » (`YouTube` Shorts).
    Chose,
    /// 1 − le taux de saut (Instagram).
    Skip,
    /// La rétention à 3 s, quand l'export la donne.
    Hold,
}

impl Measure {
    /// Le nom de la mesure, tel que l'écran le dit.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Chose => "« a choisi de regarder »",
            Self::Skip => "1 − taux de saut",
            Self::Hold => "rétention à 3 s",
        }
    }
}

/// Comment le pourcentage vu relatif d'un post a été posé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Basis {
    /// Face à la courbe durée → % vu du compte.
    Curve,
    /// Face à la médiane des posts du compte de la même tranche de durée.
    Band,
}

/// Comment un post a été regardé, en nombres : ce que les exports en
/// disent, puis ce que le moteur en tire.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Seen {
    /// Le pourcentage moyen vu ; une boucle dépasse 100.
    pub percent: Option<f64>,
    /// La durée de la vidéo, en secondes.
    pub length: Option<f64>,
    /// La part, en pourcentage, restée après l'accroche, et sa mesure.
    pub hook: Option<(Measure, f64)>,
    /// Le pourcentage vu rapporté à l'attendu du compte à cette durée.
    pub relative: Option<f64>,
    pub basis: Option<Basis>,
    /// La part restée rapportée à la médiane du compte, même mesure.
    pub held: Option<f64>,
}

/// Pose le pourcentage vu relatif et la part restée relative de chaque
/// post de `samples`, et les niveaux qu'ils donnent.
pub(crate) fn relate(samples: &mut [Sample]) {
    curve::relate(samples);
    hold(samples);
    for sample in samples.iter_mut() {
        let levels = [
            (Factor::RelativeRetention, sample.seen.relative),
            (Factor::Held, sample.seen.held),
        ];
        for (factor, value) in levels {
            if let Some(value) = value {
                sample.traits.push(Trait {
                    factor,
                    level: level(value).to_owned(),
                });
            }
        }
    }
}

/// Le niveau d'un rapport à l'ordinaire.
fn level(ratio: f64) -> &'static str {
    if ratio < 1.0 / APART {
        "moins que d'ordinaire"
    } else if ratio > APART {
        "plus que d'ordinaire"
    } else {
        "comme d'ordinaire"
    }
}

/// La part restée de chaque post, rapportée à la médiane de son compte
/// pour la même mesure ; rien quand le compte en a moins de quatre.
fn hold(samples: &mut [Sample]) {
    let mut groups: BTreeMap<(&str, &str, Measure), Vec<f64>> = BTreeMap::new();
    for sample in samples.iter() {
        if let Some((measure, share)) = sample.seen.hook {
            let key = (sample.account.as_str(), sample.network.as_str(), measure);
            groups.entry(key).or_default().push(share);
        }
    }
    let usual: BTreeMap<(String, String, Measure), f64> = groups
        .into_iter()
        .filter(|(_, shares)| shares.len() > FLOOR)
        .filter_map(|((account, network, measure), shares)| {
            let usual = median(&shares).filter(|usual| *usual > 0.0)?;
            Some(((account.to_owned(), network.to_owned(), measure), usual))
        })
        .collect();
    for sample in samples.iter_mut() {
        let Some((measure, share)) = sample.seen.hook else {
            continue;
        };
        let key = (sample.account.clone(), sample.network.clone(), measure);
        sample.seen.held = usual.get(&key).map(|usual| share / usual);
    }
}
