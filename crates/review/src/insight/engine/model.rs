//! Le modèle qui démêle les facteurs (SV-458) : une régression ridge par
//! familles de facteurs sur `ln(performance relative à J+7)`, en Rust pur
//! et déterministe.
//!
//! Les comparaisons facteur par facteur (`findings.rs`) confondent ce qui
//! va ensemble : si les vidéos courtes sortent toujours le soir, l'écart
//! du soir appartient peut-être à la durée. Le modèle pèse tous les
//! facteurs ensemble et rend l'effet propre de chacun, **toutes choses
//! égales par ailleurs**, rétréci vers ×1 d'autant plus qu'il repose sur
//! peu de posts (Hoerl et Kennard 1970 ; Efron et Morris 1975).
//!
//! - [`design`] : une colonne par niveau, par mois, par écart de groupe et
//!   par interaction déclarée ;
//! - [`tune`] : une pénalité par famille, choisie par validation croisée
//!   « un post à la fois » en forme fermée ; les `τ` de la mise en commun ;
//! - [`effects`] : chaque effet, son intervalle a posteriori et sa
//!   p-valeur, inscrits au même registre que les constats.

pub(crate) mod algebra;
pub(crate) mod bench;
pub(crate) mod design;
mod effects;
mod groups;
mod marginal;
pub(crate) mod product;
pub(crate) mod state;
pub(crate) mod tune;

use std::collections::BTreeMap;

use super::fdr::Ledger;
use super::findings::{Finding, Tested};
use super::sample::Sample;
use design::{Class, Tier};
pub(crate) use tune::Pooling;

/// Les posts qu'il faut au moins au modèle : en deçà, son plafond de
/// degrés de liberté (`n / 8`) ne lui laisse rien à dire.
const FLOOR: usize = 20;

/// Ce que le modèle dit des posts.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Model {
    /// Les effets démêlés retenus, du plus fort au plus faible.
    pub effects: Vec<Finding>,
    /// Ceux d'au moins 15 % assez probables pour être dits, que le
    /// registre ne retient pas.
    pub leads: Vec<Finding>,
    /// Tous les effets estimés, retenus ou non : de quoi mettre en regard
    /// d'un constat décrit ce qu'il devient démêlé.
    pub estimates: Vec<Finding>,
    /// Les posts et les colonnes de la matrice.
    pub posts: usize,
    pub columns: usize,
    /// Les degrés de liberté effectifs, `tr(H)`.
    pub freedom: f64,
    /// L'écart type du bruit, en log : ce qu'un post s'écarte de ce que le
    /// modèle attend de lui.
    pub noise: f64,
    /// La part de la variance de `ln(performance relative)` que le modèle
    /// prédit hors échantillon (`1 − PRESS / Σ(y − ȳ)²`), parfois négative.
    pub explained: f64,
    /// La pénalité retenue de chaque famille.
    pub penalties: Vec<(Class, f64)>,
    pub poolings: Vec<Pooling>,
    /// Ce qu'il faut au serveur pour prévoir un brouillon, réseau par
    /// réseau (SV-463).
    pub benches: Vec<bench::Bench>,
}

/// Le modèle des posts de `samples`, ses effets inscrits à `ledger` ; à
/// rendre jugés par [`settle`].
pub(crate) fn fit(samples: &[Sample], ledger: &mut Ledger) -> (Model, Vec<Tested>) {
    let Some(design) = design::design(samples).filter(|d| d.rows.len() >= FLOOR) else {
        return (silent(samples), Vec::new());
    };
    let problem = state::problem(&design);
    let Some(tuned) = tune::tune(&problem) else {
        return (silent(samples), Vec::new());
    };
    let fit = effects::Fit {
        design: &design,
        tuned: &tuned,
        samples,
    };
    let tested = effects::effects(&fit, ledger);
    let n = super::stats::as_f64(design.rows.len());
    let mean = design.y.iter().sum::<f64>() / n;
    let spread: f64 = design.y.iter().map(|y| (y - mean).powi(2)).sum();
    let model = Model {
        estimates: tested.iter().map(|t| t.finding.clone()).collect(),
        posts: design.rows.len(),
        columns: design.columns.len(),
        freedom: tuned.score.freedom,
        noise: tuned.noise.sqrt(),
        explained: 1.0 - tuned.score.press / spread.max(f64::EPSILON),
        penalties: shown(&tuned.penalties),
        poolings: tuned.poolings.clone(),
        benches: bench::benches(samples, Some(&fit)),
        ..Model::default()
    };
    (model, tested)
}

/// Le modèle de trop peu de posts : rien d'estimé, et des bancs qui
/// disent pourquoi ils se taisent.
fn silent(samples: &[Sample]) -> Model {
    Model {
        benches: bench::benches(samples, None),
        ..Model::default()
    }
}

/// Juge les effets de `tested` selon `verdicts`, comme les constats.
pub(crate) fn settle(model: &mut Model, tested: Vec<Tested>, verdicts: &[bool]) {
    (model.effects, model.leads) = super::findings::settle(tested, verdicts);
}

/// Les pénalités des familles et des mois, sans celles des groupes, dites
/// par leur `τ`.
fn shown(penalties: &BTreeMap<Class, f64>) -> Vec<(Class, f64)> {
    penalties
        .iter()
        .filter(|(class, _)| !matches!(class, Class::Pool(_)))
        .map(|(class, lambda)| (*class, *lambda))
        .collect()
}

/// Le niveau de la mise en commun dit en français.
pub(crate) const fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Niche => "niche",
        Tier::Network => "réseau",
        Tier::Account => "compte",
    }
}
