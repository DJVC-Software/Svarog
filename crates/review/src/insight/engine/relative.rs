//! La performance relative d'un post (SV-436) : ses vues à J+7 (SV-457)
//! rapportées à la médiane glissante des vues à J+7 des 20 posts
//! précédents de son compte. Un compte de 100 000 abonnés n'écrase plus un
//! compte de 2 000 : chacun se compare à lui-même, au même âge.

use std::collections::BTreeMap;

use super::age::{Reading, at_week};
use super::sample::Sample;
use super::stats::median;

/// Les posts précédents qui font la référence.
pub(super) const WINDOW: usize = 20;
/// Les posts précédents qu'il faut au moins pour dire une performance
/// relative : la médiane de moins de trois posts ne dit rien du compte.
pub(super) const FLOOR: usize = 3;
/// Au-delà : le post surperforme.
pub(crate) const OVER: f64 = 1.5;
/// En deçà : le post sous-performe.
pub(crate) const UNDER: f64 = 0.67;

/// Comment un post se place face à son compte ; le tableau de l'Analyse
/// lit [`OVER`] et [`UNDER`] eux-mêmes, seule l'épreuve nomme la place.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Over,
    Usual,
    Under,
}

/// La place d'une performance relative.
#[cfg(test)]
pub(crate) fn standing(relative: f64) -> Standing {
    if relative > OVER {
        Standing::Over
    } else if relative < UNDER {
        Standing::Under
    } else {
        Standing::Usual
    }
}

/// Pose les vues à J+7 de chaque post de `samples` à l'instant `now`,
/// puis sa performance relative.
pub(crate) fn relate(samples: &mut [Sample], now: i64) {
    age(samples, now);
    compare(samples);
}

fn age(samples: &mut [Sample], now: i64) {
    for sample in samples.iter_mut() {
        // Les vues du moment sont un relevé de plus, à l'instant de l'analyse.
        let mut readings = sample.readings.clone();
        if readings.last().is_none_or(|last| last.at < now) {
            readings.push(Reading {
                at: now,
                views: sample.views,
            });
        }
        let foreseen = sample.forecast.as_ref().map(|forecast| forecast.views);
        (sample.week, sample.maturity) = at_week(sample.at, &readings, (now, foreseen));
    }
}

/// La performance relative des posts qui ont des vues à J+7.
fn compare(samples: &mut [Sample]) {
    let mut by_account: BTreeMap<String, Vec<(i64, usize)>> = BTreeMap::new();
    let aged = samples.iter().enumerate().filter(|(_, s)| s.week.is_some());
    for (rank, sample) in aged {
        by_account
            .entry(sample.account.clone())
            .or_default()
            .push((sample.at, rank));
    }
    let mut found: Vec<(usize, Option<f64>)> = Vec::new();
    for posts in by_account.values_mut() {
        posts.sort_unstable();
        let views: Vec<f64> = posts
            .iter()
            .map(|(_, rank)| samples[*rank].week.unwrap_or_default())
            .collect();
        for (place, (_, rank)) in posts.iter().enumerate() {
            let before = &views[place.saturating_sub(WINDOW)..place];
            let reference = (before.len() >= FLOOR)
                .then(|| median(before))
                .flatten()
                .filter(|reference| *reference > 0.0);
            found.push((*rank, reference.map(|reference| views[place] / reference)));
        }
    }
    for (rank, relative) in found {
        if let Some(sample) = samples.get_mut(rank) {
            sample.relative = relative;
        }
    }
}
