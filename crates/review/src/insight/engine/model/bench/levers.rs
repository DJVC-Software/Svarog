//! Les leviers d'un brouillon (SV-463) : pour chaque niveau qu'un
//! brouillon peut porter, le meilleur changement vers un autre niveau du
//! même facteur qui a sa colonne.
//!
//! **Un changement** de `start` à `end` ajoute `Δᵀβ` en log, `Δ = end −
//! start`, d'écart type a posteriori `√(σ² ΔᵀA⁻¹Δ)` : la loi du §4.3 de
//! `moteur.md`, appliquée à un contraste de plus. Les changements
//! possibles, de tous les facteurs et de tous les niveaux de départ,
//! s'inscrivent à un registre à eux, jugé par Benjamini-Hochberg à
//! q = 0,10 : on en essaie une centaine, et le meilleur créneau parmi
//! cinquante-six sortirait souvent par hasard. Le registre de l'analyse
//! n'en compte aucun : un brouillon n'est pas un écart des posts.
//!
//! **Le créneau prévu** (SV-480) a 57 départs, les 56 créneaux et sa
//! moyenne : les compter tous ensemble ferait 3 000 essais, quand un
//! brouillon n'en affronte que 56. Chaque départ du créneau a donc son
//! registre : ses changements de créneau, plus ceux des autres facteurs,
//! qui se jugent, eux, avec les changements depuis la moyenne.
//!
//! **Choisi rétréci, chiffré relâché** (à la manière du lasso relâché,
//! Meinshausen 2007) : la règle d'une erreur type rétrécit fort, et un
//! effet net de ×2 en sortait vers ×1,5, son intervalle ne couvrant plus
//! le vrai. Le levier se choisit sur le modèle réglé (registre, mot) ;
//! son effet et son intervalle se lisent sur le même modèle, la pénalité
//! des facteurs du levier ramenée au bas de la grille.

use super::choices::Steered;
use super::terms::Net;
use super::{Lever, Steer};
use crate::insight::engine::evidence::Ratio;
use crate::insight::engine::fdr::{FDR, bh};
use crate::insight::engine::model::design::Class;
use crate::insight::engine::model::effects::ratio;
use crate::insight::engine::model::state::{State, problem};
use crate::insight::engine::model::tune::{GRID, diagonal};
use crate::insight::engine::verdict::{Word, word};

/// Un changement essayé : sa loi sur le modèle réglé, qui le juge, et
/// sur le modèle relâché, qui le chiffre.
struct Tried {
    knob: usize,
    from: usize,
    to: usize,
    ratio: Ratio,
    relaxed: Ratio,
    /// Vrai pour un changement de créneau, jugé avec son départ.
    timed: bool,
}

/// Pose sur chaque niveau de départ de `knobs` son meilleur levier.
pub(super) fn levers(net: &Net<'_>, knobs: &mut [Steered]) {
    let mut tried = Vec::new();
    let mut unknown = usize::MAX;
    for (knob, steered) in knobs.iter().enumerate() {
        if steered.steer == Steer::Series {
            continue;
        }
        let choices = &steered.choices;
        let timed = steered.steer == Steer::Slot;
        if timed {
            unknown = choices.len().saturating_sub(1);
        }
        let relaxed = relax(net, steered.steer);
        let loose = relaxed.as_ref().unwrap_or(&net.fit.tuned.state);
        for (from, start) in choices.iter().enumerate().filter(|(_, c)| c.draftable) {
            for (to, end) in choices.iter().enumerate().filter(|(_, c)| c.own) {
                if to != from {
                    let weights = (start.weights.as_slice(), end.weights.as_slice());
                    tried.push(Tried {
                        knob,
                        from,
                        to,
                        ratio: change(net, &net.fit.tuned.state, weights),
                        relaxed: change(net, loose, weights),
                        timed,
                    });
                }
            }
        }
    }
    let verdicts = judge(&tried, unknown);
    for (change, kept) in tried.iter().zip(verdicts) {
        if let Some(lever) = lever(knobs, change, kept) {
            let slot = &mut knobs[change.knob].choices[change.from].level.lever;
            if slot.as_ref().is_none_or(|held| held.effect < lever.effect) {
                *slot = Some(lever);
            }
        }
    }
}

/// Le verdict de chaque changement de `tried` : chaque départ du
/// créneau, `unknown` sa moyenne, a son registre, où les autres facteurs
/// comptent tous ; ceux-ci se jugent dans celui de la moyenne.
fn judge(tried: &[Tried], unknown: usize) -> Vec<bool> {
    let mut starts: Vec<usize> = (tried.iter())
        .filter(|change| change.timed)
        .map(|change| change.from)
        .chain([unknown])
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let mut kept = vec![false; tried.len()];
    for start in starts {
        let family: Vec<usize> = (0..tried.len())
            .filter(|at| !tried[*at].timed || tried[*at].from == start)
            .collect();
        let p: Vec<f64> = family.iter().map(|at| tried[*at].ratio.p).collect();
        for (at, verdict) in family.into_iter().zip(bh(&p, FDR)) {
            if tried[at].timed || start == unknown {
                kept[at] = verdict;
            }
        }
    }
    kept
}

/// Le levier de `change`, s'il va avec plus de vues, d'au moins 15 %,
/// retenu et au moins « probable ».
fn lever(knobs: &[Steered], change: &Tried, kept: bool) -> Option<Lever> {
    let said = word(&change.ratio, kept).filter(|said| *said >= Word::Likely)?;
    if change.ratio.effect <= 1.0 || !change.ratio.meaningful() {
        return None;
    }
    let ratio = change.relaxed;
    let to = knobs.get(change.knob)?.choices.get(change.to)?;
    Some(Lever {
        to: to.label.clone(),
        effect: ratio.effect,
        low: ratio.low80,
        high: ratio.high80,
        word: said.name(),
        ratio,
    })
}

/// Le modèle réglé, la pénalité des facteurs de `steer` au bas de la
/// grille ; rien s'il ne se factorise pas.
fn relax(net: &Net<'_>, steer: Steer) -> Option<State> {
    let mut penalties = net.fit.tuned.penalties.clone();
    for factor in steer.factors() {
        if let Some(penalty) = penalties.get_mut(&Class::Main(*factor)) {
            *penalty = GRID[0];
        }
    }
    let design = net.fit.design;
    problem(design).state(&diagonal(design, &penalties))
}

/// L'effet de passer des poids `start` aux poids `end` sous `state`, et
/// sa loi a posteriori.
fn change(net: &Net<'_>, state: &State, (start, end): (&[f64], &[f64])) -> Ratio {
    let delta: Vec<(usize, f64)> = (start.iter().zip(end).enumerate())
        .map(|(at, (a, b))| (at, b - a))
        .filter(|(_, d)| d.abs() > 1e-12)
        .collect();
    let p = net.mean.len();
    let centre: f64 = delta.iter().map(|(j, d)| d * state.beta[*j]).sum();
    let mut quadratic = 0.0;
    for (j, a) in &delta {
        for (k, b) in &delta {
            quadratic += a * b * state.inverse[j * p + k];
        }
    }
    ratio(centre, (net.fit.tuned.noise * quadratic.max(0.0)).sqrt())
}
