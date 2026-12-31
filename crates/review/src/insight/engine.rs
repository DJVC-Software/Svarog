//! Le moteur de l'analyse (SV-436, SV-457) : pur, déterministe, sans
//! disque ni réseau. Il reçoit des posts réduits à leurs facteurs
//! ([`Sample`]), pose leurs vues à J+7 et la performance relative de
//! chacun face à son compte, teste les écarts, n'en retient que ce que le
//! contrôle des fausses découvertes laisse passer, et rend les constats,
//! ce qui change maintenant, les meilleurs créneaux et les suggestions.
//!
//! Tout test d'un écart s'inscrit au même registre ([`fdr::Ledger`]) avant
//! le jugement : le modèle qui démêle les facteurs (SV-458, [`model`]) y
//! inscrit ses effets, les ruptures et l'usure (SV-461), l'accroche (SV-460)
//! y ajoutent leurs tests, et le nombre d'écarts testés reste juste. Les suggestions
//! viennent du modèle ; les écarts facteur par facteur décrivent. Les
//! essais (SV-462, [`trial`]) se jugent à part, chacun avec son risque
//! annoncé d'avance.

mod advice;
mod age;
pub(crate) mod bands;
pub(crate) mod clock;
pub(crate) mod drops;
mod early;
mod evidence;
pub(crate) mod fdr;
mod findings;
mod grid;
pub(crate) mod model;
mod now;
mod ranks;
mod regime;
mod relative;
pub(crate) mod retention;
mod sample;
mod scope;
mod sides;
mod stats;
pub(crate) mod trial;
pub(crate) mod verdict;
mod wear;

use std::collections::BTreeSet;

pub(crate) use advice::{Advice, Move};
pub(crate) use age::{Maturity, Reading};
pub(crate) use drops::{Drops, Trace};
pub(crate) use early::{Basis, Check, Forecast, Foresight, Start};
pub(crate) use evidence::Ratio;
pub(crate) use findings::Finding;
pub(crate) use grid::{Cell, Grid};
pub(crate) use model::Model;
pub(crate) use now::Trend;
#[cfg(test)]
pub(crate) use regime::SHORTS;
pub(crate) use regime::{Cause, Shift};
pub(crate) use relative::{OVER, UNDER};
#[cfg(test)]
pub(crate) use relative::{Standing, standing};
pub(crate) use retention::{Hooks, Measure, Seen};
pub(crate) use sample::{Factor, Sample, Trait};
pub(crate) use scope::Scope;
pub(crate) use sides::PROOF;
#[cfg(test)]
pub(crate) use stats::median;
pub(crate) use stats::seed;
pub(crate) use verdict::{OUT_OF_TEN, Word};
pub(crate) use wear::Wear;

/// Les suggestions rendues, au plus.
const ADVICE: usize = 6;

/// Ce que le moteur dit des posts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Study {
    /// Les posts, leur performance relative posée.
    pub samples: Vec<Sample>,
    /// Les écarts retenus, facteur par facteur, les plus forts d'abord :
    /// la description. Aucun n'est plus que « probable » : un écart que
    /// d'autres facteurs expliquent peut-être n'est jamais « solide ».
    pub findings: Vec<Finding>,
    /// Les pistes : des écarts d'au moins 15 %, assez probables pour être
    /// dits, que le contrôle des fausses découvertes ne retient pas.
    pub leads: Vec<Finding>,
    /// Les écarts testés, et ceux retenus (constats et tendances).
    pub tested: usize,
    pub retained: usize,
    pub trends: Vec<Trend>,
    /// Tous réseaux d'abord, puis un par réseau.
    pub grids: Vec<Grid>,
    pub advice: Vec<Advice>,
    /// La justesse des prévisions précoces, rejouée (SV-459).
    pub foresight: Foresight,
    /// Le modèle qui démêle les facteurs (SV-458), d'où viennent les
    /// suggestions et les constats « solides ».
    pub model: Model,
    /// Les changements de régime des comptes (SV-461).
    pub shifts: Vec<Shift>,
    /// Les niveaux qui s'usent, et les pistes d'usure (SV-461).
    pub wear: Vec<Wear>,
    /// L'accroche et l'ouverture face à la part restée après elles
    /// (SV-460).
    pub hooks: Hooks,
    /// Les gestes du montage qui vont avec des départs (SV-464).
    pub drops: Drops,
    /// Les essais qui apprendraient le plus, d'après le modèle (SV-462).
    pub proposals: Vec<trial::next::Proposal>,
}

/// L'analyse de `samples` à l'instant `now`.
pub(crate) fn study(mut samples: Vec<Sample>, now: i64) -> Study {
    let foresight = early::foresee(&mut samples, now);
    relative::relate(&mut samples, now);
    let shifts = regime::recenter(&mut samples);
    retention::relate(&mut samples);
    let mut ledger = fdr::Ledger::default();
    let mut trends = now::trends(&samples, now, &mut ledger);
    let tested = findings::test(&samples, &mut ledger);
    let (mut model, effects) = model::fit(&samples, &mut ledger);
    let worn = wear::test(&samples, &shifts, &mut ledger);
    let hooked = retention::test(&samples, &mut ledger);
    let dropped = drops::test(&samples, &mut ledger);
    let verdicts = ledger.verdicts();
    let drops = drops::settle(dropped, &verdicts, &samples);
    let wear = wear::settle(worn, &verdicts);
    let hooks = retention::settle(hooked, &verdicts);
    let (mut findings, mut leads) = findings::settle(tested, &verdicts);
    findings::described(&mut findings, &mut leads);
    model::settle(&mut model, effects, &verdicts);
    now::judge(&mut trends, &verdicts);
    let holding = trends.iter().filter(|trend| trend.holds()).count();
    let holding = holding + wear.iter().filter(|wear| wear.holds).count();
    let retained = holding + findings.len() + model.effects.len() + hooks.kept.len();
    Study {
        grids: grids(&samples),
        advice: advice::advise(&model.effects, ADVICE),
        proposals: proposals(&model, now),
        samples,
        findings,
        leads,
        tested: ledger.len(),
        retained: retained + drops.kept.len(),
        trends,
        foresight,
        model,
        shifts,
        wear,
        hooks,
        drops,
    }
}

/// Les essais qui apprendraient le plus, semés par le jour : la même
/// proposition toute la journée.
fn proposals(model: &model::Model, now: i64) -> Vec<trial::next::Proposal> {
    let day = now.div_euclid(86_400);
    trial::next::propose(&model.estimates, stats::seed(&format!("essais-{day}")))
}

/// Les grilles des créneaux : tous réseaux, puis une par réseau.
fn grids(samples: &[Sample]) -> Vec<Grid> {
    let networks: BTreeSet<&str> = samples.iter().map(|s| s.network.as_str()).collect();
    let mut grids = vec![grid::grid(samples, None)];
    grids.extend(
        networks
            .into_iter()
            .map(|network| grid::grid(samples, Some(network))),
    );
    grids
}
