//! Le modèle de la prévision (SV-459) : Szabo et Huberman (2010) à deux
//! points (Pinto et al., 2013). À un âge `t`, la croissance qui reste
//! jusqu'à J+7, `g = ln V(J+7) − ln V(t)`, vaut la croissance ordinaire
//! du compte à cet âge, plus `β` fois l'écart de la pente récente du post
//! à la pente habituelle : la vitesse des premières heures est l'indice le
//! plus sûr d'un décollage (Cheng et al., 2014).
//!
//! **La croissance du compte est rétrécie vers celle du réseau** par Bayes
//! empirique (Efron et Morris, 1975) : `c = μ + B (ā − μ)`, avec
//! `B = τ² / (τ² + σ² / n)`. Un compte de trois posts terminés reste près
//! du réseau, un compte de soixante parle pour lui. `τ` vaut 0,3 en log
//! (Gelman, 2006 : avec peu de comptes, un a priori plutôt qu'une
//! estimation qui s'effondre), et ne s'estime qu'à partir de trois comptes
//! d'au moins trente posts. `β` est rétréci vers zéro comme si cinq posts
//! sans vitesse s'y ajoutaient, et borné : la vitesse d'un post ne fait
//! pas perdre de vues, ni plus que doubler sa propre pente.

use std::collections::BTreeMap;

use super::super::stats::as_f64;

/// Les posts terminés qu'il faut au moins pour prévoir par le réseau.
pub(super) const REFERENCES: usize = 5;
/// L'écart typique a priori entre la croissance de deux comptes, en log.
const TAU: f64 = 0.3;
/// Il faut tant de comptes d'au moins [`ESTIMATED`] posts pour estimer `τ`.
const ACCOUNTS: usize = 3;
const ESTIMATED: usize = 30;
/// Le rétrécissement de `β`, en posts.
const SHRINK: f64 = 5.0;

/// Un post terminé vu à un âge : son compte, sa croissance jusqu'à J+7 et
/// sa pente récente, s'il en a une.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Record {
    /// Le rang de son compte parmi les comptes de l'analyse.
    pub account: usize,
    pub growth: f64,
    pub slope: Option<f64>,
}

/// Le modèle ajusté sur les posts d'un réseau à un âge.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fit {
    beta: f64,
    /// La pente moyenne du réseau.
    pace: f64,
    /// La croissance du réseau, et celle de chaque compte rétrécie.
    common: f64,
    accounts: BTreeMap<usize, f64>,
}

impl Fit {
    /// Le modèle de `records`, à un âge où il reste `span` à vivre jusqu'à
    /// J+7 (en log de l'âge) ; rien sous [`REFERENCES`] posts.
    pub(super) fn new(records: &[Record], span: f64) -> Option<Self> {
        if records.len() < REFERENCES {
            return None;
        }
        let (beta, pace) = beta(records, span);
        let adjusted: Vec<(usize, f64)> = records
            .iter()
            .map(|r| {
                (
                    r.account,
                    r.growth - beta * (r.slope.unwrap_or(pace) - pace),
                )
            })
            .collect();
        let (common, accounts) = shrink(&adjusted);
        Some(Self {
            beta,
            pace,
            common,
            accounts,
        })
    }

    /// La croissance prévue d'un post de `account`, de pente `slope` ;
    /// jamais négative.
    pub(super) fn growth(&self, account: usize, slope: Option<f64>) -> f64 {
        let base = self.accounts.get(&account).copied().unwrap_or(self.common);
        (base + self.beta * (slope.unwrap_or(self.pace) - self.pace)).max(0.0)
    }
}

/// `β` sur les écarts à la moyenne de chaque compte, et la pente moyenne
/// du réseau.
fn beta(records: &[Record], span: f64) -> (f64, f64) {
    let mut by: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
    for record in records {
        if let Some(slope) = record.slope {
            by.entry(record.account)
                .or_default()
                .push((slope, record.growth));
        }
    }
    let (mut sxx, mut sxy, mut sum, mut count) = (0.0, 0.0, 0.0, 0usize);
    for pairs in by.values() {
        let n = as_f64(pairs.len());
        let mx = pairs.iter().map(|p| p.0).sum::<f64>() / n;
        let my = pairs.iter().map(|p| p.1).sum::<f64>() / n;
        for (x, y) in pairs {
            sxx += (x - mx).powi(2);
            sxy += (x - mx) * (y - my);
        }
        sum += mx * n;
        count += pairs.len();
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    let pace = sum / as_f64(count);
    if sxx <= f64::EPSILON {
        return (0.0, pace);
    }
    let shrunk = sxy / (sxx * (1.0 + SHRINK / as_f64(count)));
    (shrunk.clamp(0.0, 2.0 * span), pace)
}

/// La croissance du réseau, et celle de chaque compte rétrécie vers elle.
fn shrink(adjusted: &[(usize, f64)]) -> (f64, BTreeMap<usize, f64>) {
    let mut by: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for (account, growth) in adjusted {
        by.entry(*account).or_default().push(*growth);
    }
    let total = as_f64(adjusted.len());
    let common = adjusted.iter().map(|a| a.1).sum::<f64>() / total;
    let means: Vec<(usize, f64, f64)> = by
        .iter()
        .map(|(account, values)| {
            let n = as_f64(values.len());
            (*account, values.iter().sum::<f64>() / n, n)
        })
        .collect();
    let within: f64 = by
        .values()
        .zip(&means)
        .flat_map(|(values, mean)| values.iter().map(move |v| (v - mean.1).powi(2)))
        .sum();
    let free = total - as_f64(means.len());
    let sigma = if free >= 1.0 { within / free } else { 0.0 };
    let tau = between(&by, &means, (common, sigma));
    let accounts = means
        .into_iter()
        .map(|(account, mean, n)| {
            let weight = tau / (tau + sigma / n);
            let weight = if weight.is_finite() { weight } else { 1.0 };
            (account, common + weight * (mean - common))
        })
        .collect();
    (common, accounts)
}

/// `τ²` : l'a priori, sauf avec assez de grands comptes pour l'estimer
/// (méthode des moments, au moins un dixième de l'a priori).
fn between(by: &BTreeMap<usize, Vec<f64>>, means: &[(usize, f64, f64)], at: (f64, f64)) -> f64 {
    let (common, sigma) = at;
    let large = by.values().filter(|v| v.len() >= ESTIMATED).count();
    if large < ACCOUNTS {
        return TAU * TAU;
    }
    let k = as_f64(means.len());
    let spread = means.iter().map(|m| (m.1 - common).powi(2)).sum::<f64>() / (k - 1.0);
    let noise = means.iter().map(|m| sigma / m.2).sum::<f64>() / k;
    (spread - noise).max(TAU * TAU / 10.0)
}
