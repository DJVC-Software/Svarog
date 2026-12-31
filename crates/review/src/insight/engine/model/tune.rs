//! Le réglage des pénalités (SV-458), sans rien tirer au hasard.
//!
//! **Une pénalité par famille** de facteurs, et une pour les mois, prise
//! sur une grille fixe de douze valeurs (×0,5 à ×1 024) par l'erreur « un
//! post à la fois » (PRESS), une famille après l'autre, deux passes : la
//! plus forte dont PRESS ne dépasse le minimum que d'au plus une erreur
//! type de leur écart, mesurée post à post (la règle d'une erreur type,
//! Breiman et al. 1984, appariée). Le minimum seul se laisse prendre aux
//! écarts du hasard : sur des posts sans effet, il retenait parfois une
//! famille entière ; l'écart apparié, lui, reste étroit quand un effet
//! est net, et la pénalité n'écrase pas ce qui se voit. Une famille n'a jamais une pénalité si faible que
//! les degrés de liberté effectifs du modèle dépassent `n / 8` : avec 40
//! posts, le modèle ne s'offre pas plus de 5 paramètres pleins.
//!
//! **Les écarts des groupes** (niche, réseau, compte) suivent un a priori
//! demi-normal d'échelle `τ = 0,3` en log, soit ±35 % d'écart typique
//! (Gelman 2006) : leur pénalité est `σ² / τ²`. `τ` reste à 0,3 tant que le
//! niveau n'a pas trois groupes de 30 posts ; au-delà, il est le mode a
//! posteriori, vraisemblance marginale du ridge fois l'a priori, sur une
//! grille de huit valeurs.
//!
//! Les interactions déclarées prennent quatre fois la pénalité de leur
//! facteur (principe de hiérarchie, `recherche-moteur-2026.md` § 1.3).

use std::collections::BTreeMap;

use super::design::{Class, Design, Role, Tier};
use super::state::{Problem, Score, State, Step};
use crate::insight::engine::sample::Factor;
use crate::insight::engine::stats::as_f64;

/// La grille des pénalités d'une famille.
pub(crate) const GRID: [f64; 12] = [
    0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1024.0,
];
/// La pénalité de départ, au milieu de la grille : partir trop haut
/// laisserait la première famille réglée prendre l'effet de celles qui
/// attendent leur tour.
const START: f64 = 8.0;
/// Les passes sur toutes les familles.
const SWEEPS: usize = 2;
/// Les degrés de liberté effectifs au plus : `n / 8`.
const SHARE: f64 = 8.0;
/// Une interaction est pénalisée quatre fois plus que son facteur.
pub(crate) const CROSS: f64 = 4.0;
/// L'ordonnée à l'origine, presque libre : juste assez pour que `A` reste
/// définie positive.
const FREE: f64 = 1e-6;
/// L'échelle de l'a priori demi-normal des écarts de groupe, en log.
pub(crate) const PRIOR: f64 = 0.3;
/// Les `τ` essayés quand il s'estime, du plus large au plus serré.
const TAUS: [f64; 8] = [0.6, 0.45, 0.3, 0.2, 0.15, 0.1, 0.07, 0.05];
/// Pour estimer `τ` : trois groupes d'au moins 30 posts.
const GROUPS: usize = 3;
const GROUP_POSTS: usize = 30;

/// Le `τ` d'un niveau de la mise en commun, et s'il a été estimé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pooling {
    pub tier: Tier,
    pub tau: f64,
    pub estimated: bool,
}

/// Les pénalités réglées et l'ajustement qu'elles donnent.
#[derive(Clone, Debug)]
pub(crate) struct Tuned {
    pub penalties: BTreeMap<Class, f64>,
    pub poolings: Vec<Pooling>,
    pub state: State,
    pub score: Score,
    /// La variance du bruit, `RSS / (n − tr H)`, en log².
    pub noise: f64,
}

/// La pénalité de chaque colonne de `design`.
pub(crate) fn diagonal(design: &Design, penalties: &BTreeMap<Class, f64>) -> Vec<f64> {
    let of = |class: Class| penalties.get(&class).copied().unwrap_or(START);
    (design.columns.iter())
        .map(|column| match (column.class, slope(column)) {
            (Class::Free, _) => FREE,
            (Class::Cross(factor), _) => CROSS * of(Class::Main(factor)),
            (class, Some(factor)) => of(class) + of(Class::Main(factor)),
            (class, None) => of(class),
        })
        .collect()
}

/// Le facteur d'un écart de groupe sur un niveau. Sa pénalité est celle
/// du groupe **plus** celle du facteur : un écart de groupe n'est jamais
/// moins rétréci que l'effet commun. Sans cela, quand chaque groupe a son
/// écart, la somme des écarts refait l'effet commun à moindre coût, la
/// validation croisée ne les distingue plus, et l'effet commun s'efface.
fn slope(column: &super::design::Column) -> Option<Factor> {
    match &column.role {
        Role::Group {
            of: Some(found), ..
        } => Some(found.factor),
        _ => None,
    }
}

/// Règle les pénalités de `problem` ; rien si aucun ajustement ne se
/// calcule.
pub(crate) fn tune(problem: &Problem<'_>) -> Option<Tuned> {
    let design = problem.design;
    let n = as_f64(design.rows.len());
    let mut classes: Vec<Class> = Vec::new();
    for column in &design.columns {
        if matches!(column.class, Class::Main(_) | Class::Period)
            && !classes.contains(&column.class)
        {
            classes.push(column.class);
        }
    }
    let mut noise = variance(&design.y).max(1e-4);
    let mut penalties: BTreeMap<Class, f64> = classes.iter().map(|c| (*c, START)).collect();
    let mut poolings = prior();
    set_pools(&mut penalties, &poolings, noise);
    for _ in 0..SWEEPS {
        let mut last = None;
        for class in &classes {
            let (best, score) = loo(problem, &penalties, *class)?;
            penalties.insert(*class, best);
            last = Some(score);
        }
        // Le dernier balayage a déjà l'ajustement aux pénalités retenues.
        let score = match last {
            Some(score) => score,
            None => problem.score(&problem.state(&diagonal(design, &penalties))?),
        };
        noise = residual(&score, n);
        poolings = pools(problem, &penalties, noise)?;
        set_pools(&mut penalties, &poolings, noise);
    }
    let state = problem.state(&diagonal(design, &penalties))?;
    let score = problem.score(&state);
    Some(Tuned {
        noise: residual(&score, n),
        penalties,
        poolings,
        state,
        score,
    })
}

/// `τ` à l'a priori pour chaque niveau.
fn prior() -> Vec<Pooling> {
    [Tier::Niche, Tier::Network, Tier::Account]
        .into_iter()
        .map(|tier| Pooling {
            tier,
            tau: PRIOR,
            estimated: false,
        })
        .collect()
}

/// Pose la pénalité `σ² / τ²` de chaque niveau de `poolings`.
fn set_pools(penalties: &mut BTreeMap<Class, f64>, poolings: &[Pooling], noise: f64) {
    for pooling in poolings {
        let lambda = noise / (pooling.tau * pooling.tau);
        penalties.insert(Class::Pool(pooling.tier), lambda);
    }
}

/// La pénalité de `class` retenue par la règle d'une erreur type sous le
/// plafond des degrés de liberté, la plus forte de la grille si aucune ne
/// le respecte, et ce que vaut l'ajustement qu'elle donne.
fn loo(
    problem: &Problem<'_>,
    penalties: &BTreeMap<Class, f64>,
    class: Class,
) -> Option<(f64, Score)> {
    let design = problem.design;
    let mut base = penalties.clone();
    base.insert(class, GRID[0]);
    let state = problem.state(&diagonal(design, &base))?;
    let step = step(design, class);
    let amounts: Vec<f64> = GRID.iter().map(|g| g - GRID[0]).collect();
    let ceiling = as_f64(design.rows.len()) / SHARE;
    let scores: Vec<(f64, Score)> = (GRID.iter().copied())
        .zip(problem.scan(&state, &step, &amounts))
        .filter_map(|(lambda, score)| Some((lambda, score?)))
        .collect();
    let feasible = || (scores.iter()).filter(|(_, s)| s.freedom <= ceiling && s.press.is_finite());
    let least = feasible().min_by(|a, b| a.1.press.total_cmp(&b.1.press));
    let chosen = match least {
        Some((_, least)) => feasible()
            .filter(|(_, s)| s.press - least.press <= paired(s, least))
            .max_by(|a, b| a.0.total_cmp(&b.0)),
        None => scores.last(),
    };
    chosen.cloned()
}

/// L'erreur type de l'écart de PRESS entre deux ajustements, post à post :
/// `√n` fois l'écart type des différences de carrés.
fn paired(a: &Score, b: &Score) -> f64 {
    let gaps: Vec<f64> = a
        .squares
        .iter()
        .zip(&b.squares)
        .map(|(x, y)| x - y)
        .collect();
    let n = as_f64(gaps.len()).max(1.0);
    let mean = gaps.iter().sum::<f64>() / n;
    let spread = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    (n * spread).sqrt()
}

/// Les colonnes que la pénalité de `class` règle : celles de la famille,
/// et ses interactions, à quatre fois.
pub(crate) fn step(design: &Design, class: Class) -> Step {
    let mut step = Step {
        leverage: true,
        ..Step::default()
    };
    for (at, column) in design.columns.iter().enumerate() {
        let weight = match (class, column.class) {
            (wanted, found) if wanted == found => 1.0,
            (Class::Main(factor), Class::Cross(crossed)) if factor == crossed => CROSS,
            (Class::Main(factor), Class::Pool(_)) if slope(column) == Some(factor) => 1.0,
            _ => continue,
        };
        step.columns.push(at);
        step.weights.push(weight);
    }
    step
}

/// Le `τ` de chaque niveau : l'a priori, ou son mode a posteriori quand
/// le niveau a assez de groupes assez grands.
fn pools(
    problem: &Problem<'_>,
    penalties: &BTreeMap<Class, f64>,
    noise: f64,
) -> Option<Vec<Pooling>> {
    let mut found = Vec::new();
    for tier in [Tier::Niche, Tier::Network, Tier::Account] {
        let large = (problem.design.columns.iter())
            .filter(|c| matches!(&c.role, Role::Group { tier: t, of: None, .. } if *t == tier))
            .filter(|c| c.posts >= GROUP_POSTS)
            .count();
        let tau = if large >= GROUPS {
            super::marginal::mode(problem, penalties, (tier, noise), &TAUS)?
        } else {
            PRIOR
        };
        found.push(Pooling {
            tier,
            tau,
            estimated: large >= GROUPS,
        });
    }
    Some(found)
}

/// `RSS / (n − tr H)`, la variance du bruit.
fn residual(score: &Score, n: f64) -> f64 {
    (score.rss / (n - score.freedom).max(1.0)).max(1e-6)
}

fn variance(values: &[f64]) -> f64 {
    let n = as_f64(values.len());
    let mean = values.iter().sum::<f64>() / n.max(1.0);
    values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)
}
