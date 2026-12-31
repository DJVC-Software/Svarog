//! Les changements de régime d'un compte (SV-461) : un nouvel algorithme,
//! une nouvelle série, un nouveau public, et l'ordinaire du compte n'est
//! plus le même. Comparer ses posts d'après à la médiane de ceux d'avant
//! les dirait tous meilleurs, ou tous moins bons.
//!
//! La série est celle des `ln(vues à J+7)` de chaque compte, dans l'ordre
//! de publication : leur performance face à l'ordinaire **fixe** du
//! compte, pas face à la médiane glissante, qui s'adapte à la rupture et la
//! masquerait. Un compte Buffer est sur un seul réseau : la série est par
//! compte et par réseau. BOCPD ([`bocpd`]) repère les ruptures, le CUSUM
//! ([`cusum`]) les contrôle ; la rupture de mesure des vues Shorts du 31
//! mars 2025 est posée d'office. Après une rupture, la référence du compte
//! repart du nouveau régime ([`rebase`]).
//!
//! Rien de tout cela ne s'inscrit au registre des fausses découvertes :
//! une rupture placée là où les deux côtés diffèrent le plus n'a pas de
//! p-valeur honnête. La rigueur vient des deux méthodes ensemble, mesurée
//! sur des séries simulées (`insight/tests/regime.rs`).

mod bocpd;
mod cusum;
mod rebase;

use std::collections::BTreeMap;

use super::sample::Sample;
use super::stats::median;
use bocpd::{Prior, RECENT};

/// Le 31 mars 2025 à minuit, à Paris : `YouTube` compte depuis une vue des
/// Shorts à chaque lancement, sans durée minimale (annonce de mars 2025).
pub(crate) const SHORTS: i64 = 1_743_372_000;
/// Le réseau dont la mesure a changé ce jour-là.
const SHORTS_NETWORK: &str = "youtube";
/// La probabilité d'une rupture récente qui donne l'alerte.
const ALARM: f64 = 0.7;
/// Les posts qu'il faut au moins dans un régime, avant comme après.
const RUN: usize = 6;
/// L'écart, en posts, entre une rupture de BOCPD et celle du CUSUM qui la
/// confirme.
const CONFIRM: usize = 4;
/// Les posts de chaque régime qui disent l'écart de l'ordinaire.
const SPAN: usize = 20;
/// L'écart d'ordinaire en deçà duquel une rupture ne change rien qui
/// vaille d'être dit : le seuil des constats.
const MEANINGFUL: f64 = 1.15;

/// Pourquoi l'ordinaire d'un compte a changé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// Le réseau a changé sa façon de compter.
    Measure,
    /// Les vues du compte ont changé de niveau.
    Detected,
}

/// Un changement de régime d'un compte.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shift {
    pub account: String,
    pub network: String,
    /// Le premier post du nouveau régime, ou le jour du changement de mesure.
    pub at: i64,
    /// L'ordinaire du nouveau régime rapporté à celui d'avant.
    pub factor: f64,
    /// Les posts du nouveau régime.
    pub posts: usize,
    pub cause: Cause,
}

/// Repère les changements de régime de chaque compte de `samples` (leurs
/// vues à J+7 posées), et refait la performance relative de ses posts face
/// à l'ordinaire de leur régime.
pub(crate) fn recenter(samples: &mut [Sample]) -> Vec<Shift> {
    let mut accounts: BTreeMap<String, Vec<(i64, usize)>> = BTreeMap::new();
    for (rank, sample) in samples.iter().enumerate() {
        if sample.week.is_some_and(|week| week > 0.0) {
            let posts = accounts.entry(sample.account.clone()).or_default();
            posts.push((sample.at, rank));
        }
    }
    let mut shifts = Vec::new();
    for posts in accounts.values_mut() {
        posts.sort_unstable();
        shifts.extend(account(samples, posts));
    }
    shifts
}

/// Les changements de régime d'un compte, ses `posts` (instant, rang dans
/// `samples`) dans l'ordre, et la performance relative refaite de chacun.
fn account(samples: &mut [Sample], posts: &[(i64, usize)]) -> Vec<Shift> {
    let views: Vec<f64> = posts
        .iter()
        .map(|(_, rank)| samples[*rank].week.unwrap_or_default())
        .collect();
    let Some(first) = posts.first().map(|(_, rank)| &samples[*rank]) else {
        return Vec::new();
    };
    let (account, network) = (first.account.clone(), first.network.clone());
    let starts = meaningful(&views, starts(&views, posts, &network));
    if starts.is_empty() {
        return Vec::new();
    }
    let factors = rebase::factors(&views, &starts);
    for ((_, rank), relative) in posts
        .iter()
        .zip(rebase::relative(&views, &starts, &factors))
    {
        samples[*rank].relative = relative;
    }
    let ends = starts.iter().skip(1).map(|(start, _)| *start);
    let ends: Vec<usize> = ends.chain([views.len()]).collect();
    let shift = |(((start, cause), factor), end): (((&usize, &Cause), &f64), usize)| Shift {
        account: account.clone(),
        network: network.clone(),
        at: if *cause == Cause::Measure {
            SHORTS
        } else {
            posts[*start].0
        },
        factor: *factor,
        posts: end - start,
        cause: *cause,
    };
    starts
        .iter()
        .map(|(start, cause)| (start, cause))
        .zip(&factors)
        .zip(ends)
        .map(shift)
        .collect()
}

/// Les ruptures de `starts` qui changent l'ordinaire d'au moins 15 % :
/// une série de posts plus bas puis un retour au niveau d'avant font une
/// rupture pour BOCPD, pas un changement d'ordinaire. La rupture de mesure
/// reste toujours.
fn meaningful(views: &[f64], mut starts: Vec<(usize, Cause)>) -> Vec<(usize, Cause)> {
    while let Some(weak) = rebase::factors(views, &starts)
        .iter()
        .zip(&starts)
        .position(|(factor, (_, cause))| {
            *cause == Cause::Detected && (1.0 / MEANINGFUL..MEANINGFUL).contains(factor)
        })
    {
        starts.remove(weak);
    }
    starts
}

/// Les premiers posts des régimes de la série `views`, publiés à `posts`
/// sur `network`, sauf le premier : la rupture de mesure connue, puis
/// celles repérées de part et d'autre.
fn starts(views: &[f64], posts: &[(i64, usize)], network: &str) -> Vec<(usize, Cause)> {
    let series: Vec<f64> = views.iter().map(|views| views.ln()).collect();
    let known = (network == SHORTS_NETWORK)
        .then(|| posts.iter().position(|(at, _)| *at >= SHORTS))
        .flatten()
        .filter(|start| *start > 0);
    let bounds: Vec<usize> = [0].into_iter().chain(known).chain([series.len()]).collect();
    let mut starts = Vec::new();
    for pair in bounds.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if from > 0 {
            starts.push((from, Cause::Measure));
        }
        let found = detect(&series[from..to]);
        starts.extend(
            found
                .into_iter()
                .map(|start| (from + start, Cause::Detected)),
        );
    }
    starts
}

/// Les ruptures de `series` que BOCPD repère et que le CUSUM confirme.
fn detect(series: &[f64]) -> Vec<usize> {
    if series.len() < 2 * RUN {
        return Vec::new();
    }
    let Some(scale) = scale(series) else {
        return Vec::new();
    };
    let prior = Prior {
        mean: median(series).unwrap_or_default(),
        kappa: 1.0,
        alpha: 3.0,
        beta: 2.0 * scale * scale,
    };
    let checks = cusum::changes(series, scale);
    let confirmed = |start: usize| checks.iter().any(|check| check.abs_diff(start) <= CONFIRM);
    candidates(series, prior)
        .into_iter()
        .filter(|start| confirmed(*start))
        .collect()
}

/// Les ruptures de BOCPD : à chaque alerte, le début de la série la plus
/// probable ; les alertes d'une même rupture n'en font qu'une, la plus
/// sûre ; chaque régime a au moins [`RUN`] posts.
fn candidates(series: &[f64], prior: Prior) -> Vec<usize> {
    let mut found: Vec<(usize, f64)> = Vec::new();
    for step in bocpd::steps(series, prior) {
        if step.recent < ALARM || series.len() - step.start < RUN {
            continue;
        }
        match found.last_mut() {
            Some(last) if last.0.abs_diff(step.start) < RECENT => {
                if step.recent > last.1 {
                    *last = (step.start, step.recent);
                }
            }
            last => {
                let before = last.map_or(0, |last| last.0);
                if step.start.saturating_sub(before) >= RUN {
                    found.push((step.start, step.recent));
                }
            }
        }
    }
    found.into_iter().map(|(start, _)| start).collect()
}

/// L'écart type d'un post à l'autre, robuste aux ruptures : l'écart
/// absolu médian des différences successives, ramené à un écart type
/// (÷ 0,6745, ÷ √2 car une différence en porte deux). Rien si plus de la
/// moitié des posts se suivent à l'identique : sans bruit mesurable, un
/// écart ne se juge pas.
fn scale(series: &[f64]) -> Option<f64> {
    let steps: Vec<f64> = series
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    let deviation = median(&steps)? / 0.674_5 / std::f64::consts::SQRT_2;
    (deviation > 0.0).then_some(deviation)
}
