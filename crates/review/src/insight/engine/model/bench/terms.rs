//! La ligne d'un brouillon sur les colonnes du modèle (SV-463), un
//! facteur à la fois : le poids que chaque colonne prend pour un post du
//! réseau à tel niveau, ou à sa moyenne quand le brouillon ne le connaît
//! pas.
//!
//! **Un niveau qui a sa colonne** la prend, avec son interaction déclarée
//! sur le réseau et l'écart de chaque groupe (niche, compte) sur ce
//! niveau, pesé par la part des posts du réseau dans le groupe : le
//! brouillon ne dit pas sous quel compte il sortira. Un niveau trop rare
//! pour sa colonne prend celle des niveaux rares ; un facteur inconnu, la
//! moyenne de ses colonnes sur le réseau.

use super::super::design::{Class, Column, Role, Tier};
use super::super::effects::Fit;
use crate::buffer::paris;
use crate::insight::engine::sample::{Factor, Trait};
use crate::insight::engine::stats::as_f64;

/// Les facteurs que le brouillon fixe ou laisse à sa moyenne lui-même :
/// tout autre facteur est dans la base, à sa moyenne sur le réseau.
const STEERED: [Factor; 12] = [
    Factor::Duration,
    Factor::Cuts,
    Factor::Subtitles,
    Factor::Music,
    Factor::Hook,
    Factor::OpeningText,
    Factor::OpeningVoice,
    Factor::OpeningCut,
    Factor::Weekday,
    Factor::Hour,
    Factor::Slot,
    Factor::Series,
];

/// Les posts d'un réseau dans l'ajustement.
pub(super) struct Net<'a> {
    pub fit: &'a Fit<'a>,
    pub network: &'a str,
    /// Leurs lignes dans la matrice.
    pub rows: Vec<usize>,
    /// La part d'entre eux où chaque colonne vaut 1.
    pub mean: Vec<f64>,
}

impl Net<'_> {
    /// `xᵀβ` des poids `weights`.
    pub(super) fn apply(&self, weights: &[f64]) -> f64 {
        let beta = &self.fit.tuned.state.beta;
        weights.iter().zip(beta).map(|(w, b)| w * b).sum()
    }

    /// Des poids nuls, un par colonne.
    pub(super) fn zeros(&self) -> Vec<f64> {
        vec![0.0; self.mean.len()]
    }
}

/// Les posts de `network` dans `fit` ; rien s'il n'en a aucun.
pub(super) fn net<'a>(fit: &'a Fit<'a>, network: &'a str) -> Option<Net<'a>> {
    let design = fit.design;
    let rows: Vec<usize> = (0..design.rows.len())
        .filter(|row| fit.samples[design.samples[*row]].network == network)
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut mean = vec![0.0; design.columns.len()];
    let share = 1.0 / as_f64(rows.len());
    for row in &rows {
        for column in &design.rows[*row] {
            mean[*column] += share;
        }
    }
    Some(Net {
        fit,
        network,
        rows,
        mean,
    })
}

/// Le facteur dont une colonne dépend : un niveau, une interaction, ou
/// l'écart d'un groupe sur un niveau.
fn owner(column: &Column) -> Option<Factor> {
    match (&column.class, &column.role) {
        (Class::Main(factor) | Class::Cross(factor), _) => Some(*factor),
        (Class::Pool(_), Role::Group { of: Some(of), .. }) => Some(of.factor),
        _ => None,
    }
}

/// Les poids de ce qui ne dépend pas du montage : l'ordonnée, le réseau,
/// les groupes et les autres facteurs à leur moyenne sur le réseau, le
/// mois du post le plus récent.
pub(super) fn base(net: &Net<'_>) -> Vec<f64> {
    let latest = latest(net);
    let columns = &net.fit.design.columns;
    (columns.iter().zip(&net.mean).enumerate())
        .map(|(at, (column, mean))| match (&column.role, owner(column)) {
            (Role::Month(_), _) => f64::from(u8::from(latest == Some(at))),
            (_, Some(factor)) if STEERED.contains(&factor) => 0.0,
            _ => *mean,
        })
        .collect()
}

/// La colonne du mois du post le plus récent du modèle.
fn latest(net: &Net<'_>) -> Option<usize> {
    let (design, samples) = (net.fit.design, net.fit.samples);
    let at = design
        .samples
        .iter()
        .map(|place| samples[*place].at)
        .max()?;
    let civil = paris::to_paris(at);
    let month = Role::Month(format!("{}-{:02}", civil.year, civil.month));
    design
        .columns
        .iter()
        .position(|column| column.role == month)
}

/// Ajoute à `weights` la moyenne sur le réseau des colonnes de `factor`.
pub(super) fn marginal(net: &Net<'_>, factor: Factor, weights: &mut [f64]) {
    for (at, column) in net.fit.design.columns.iter().enumerate() {
        if owner(column) == Some(factor) {
            weights[at] += net.mean[at];
        }
    }
}

/// Ajoute à `weights` les colonnes d'un post du réseau qui porte
/// `found` ; vrai si le niveau a sa colonne.
pub(super) fn level(net: &Net<'_>, found: &Trait, weights: &mut [f64]) -> bool {
    let columns = &net.fit.design.columns;
    let own = Role::Level(found.clone());
    if !columns.iter().any(|column| column.role == own) {
        let rare = Role::Rare(found.factor);
        match columns.iter().position(|column| column.role == rare) {
            Some(at) => weights[at] += 1.0,
            None => marginal(net, found.factor, weights),
        }
        return false;
    }
    for (at, column) in columns.iter().enumerate() {
        weights[at] += match &column.role {
            Role::Level(level) if level == found => 1.0,
            Role::Cross { network, of } if of == found && network == net.network => 1.0,
            Role::Group {
                tier,
                group,
                of: Some(of),
            } if of == found => share(net, *tier, group),
            _ => 0.0,
        };
    }
    true
}

/// La part des posts du réseau dans le groupe `group` de `tier`.
fn share(net: &Net<'_>, tier: Tier, group: &str) -> f64 {
    let (design, samples) = (net.fit.design, net.fit.samples);
    let inside = net.rows.iter().filter(|row| {
        let sample = &samples[design.samples[**row]];
        match tier {
            Tier::Niche => sample.niche.as_deref() == Some(group),
            Tier::Network => sample.network == group,
            Tier::Account => sample.account == group,
        }
    });
    as_f64(inside.count()) / as_f64(net.rows.len())
}
