//! Prévoir tôt les vues d'un post (SV-459) : pour un post d'une heure à
//! sept jours, ses vues à J+7 prévues par le modèle de `fit.rs` (la
//! croissance ordinaire de son compte à son âge, rétrécie vers son
//! réseau, corrigée par sa vitesse), une fourchette conforme tirée des
//! erreurs passées (`backtest.rs`), et son centile de trajectoire
//! (`start.rs`).
//!
//! La justesse se mesure en rejouant l'histoire : à +1 h, +6 h et +24 h,
//! chaque post terminé est prévu avec ce qu'on savait alors ; l'écran dit
//! l'erreur médiane et combien de fois la fourchette a tenu.
//!
//! Rien n'y est testé contre une hypothèse : ni p-valeur ni constat, rien
//! à inscrire au registre des fausses découvertes.

mod backtest;
mod fit;
mod path;
mod start;

pub(crate) use start::Start;

use std::collections::BTreeMap;

use super::age::{Reading, WEEK};
use super::sample::Sample;
use super::stats::median;
use backtest::{Outcome, Track};
use fit::Fit;
use path::{Path, log_age};

const HOUR: i64 = 3_600;
/// En deçà, un post est trop jeune pour qu'on prévoie quoi que ce soit.
const EARLIEST: i64 = HOUR;
/// Les âges rejoués : la fourchette d'un post vient de l'âge rejoué juste
/// en deçà du sien, plus large que celle de son âge exact.
const GRID: [i64; 9] = [1, 2, 3, 6, 12, 24, 48, 72, 120];
/// Les âges que l'écran rapporte, en heures.
const HORIZONS: [i64; 3] = [1, 6, 24];

/// D'où vient la fourchette d'une prévision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Basis {
    /// Des erreurs passées du compte.
    Account,
    /// De celles du réseau : le compte en a moins de vingt.
    Network,
    /// D'aucune : trop peu d'erreurs connues, ou trop peu de posts
    /// terminés pour un modèle (la pente du post seul prolonge alors ses
    /// vues).
    Wide,
}

/// Les vues à J+7 prévues d'un post jeune.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Forecast {
    /// L'âge du post, en secondes.
    pub age: i64,
    pub views: f64,
    /// 8 fois sur 10 entre ces vues ; rien pour une fourchette large.
    pub range: Option<(f64, f64)>,
    pub basis: Basis,
    /// Son rang parmi les posts d'avant de son compte au même âge, sur 100.
    pub centile: Option<f64>,
    pub start: Option<Start>,
}

/// La justesse des prévisions, rejouée à un âge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Check {
    /// L'âge, en heures.
    pub hours: i64,
    /// Les posts terminés prévus à cet âge.
    pub posts: usize,
    /// L'erreur médiane en log, `|ln vraies − ln prévues|`.
    pub error: Option<f64>,
    /// Ceux qui avaient une fourchette, et ceux qui y sont tombés.
    pub framed: usize,
    pub inside: usize,
}

/// Ce que l'histoire rejouée dit des prévisions, à chaque âge rapporté.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Foresight {
    pub checks: Vec<Check>,
}

/// Pose la prévision de chaque post jeune de `samples` à `now`, et rend la
/// justesse des prévisions rejouées.
pub(crate) fn foresee(samples: &mut [Sample], now: i64) -> Foresight {
    let tracks = tracks(samples, now);
    let replays: Vec<Vec<Outcome>> = GRID
        .iter()
        .map(|hours| backtest::replay(&tracks, hours * HOUR))
        .collect();
    for (rank, sample) in samples.iter_mut().enumerate() {
        let age = now - sample.at;
        sample.forecast = (EARLIEST..WEEK)
            .contains(&age)
            .then(|| forecast(&tracks, &replays, (rank, age), now))
            .flatten();
    }
    let checks = HORIZONS
        .iter()
        .filter_map(|hours| {
            let place = GRID.iter().position(|grid| grid == hours)?;
            Some(check(*hours, replays.get(place)?))
        })
        .collect();
    Foresight { checks }
}

/// La trajectoire de chaque post : ses relevés et ses vues du moment ; son
/// compte et son réseau réduits à des rangs.
fn tracks(samples: &[Sample], now: i64) -> Vec<Track> {
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let mut rank = |name: String| -> usize {
        let next = names.len();
        *names.entry(name).or_insert(next)
    };
    samples
        .iter()
        .map(|sample| {
            let mut readings = sample.readings.clone();
            if readings.last().is_none_or(|last| last.at < now) {
                readings.push(Reading {
                    at: now,
                    views: sample.views,
                });
            }
            let path = Path::new(sample.at, &readings);
            Track {
                // Un réseau ne se confond jamais avec un compte du même nom.
                account: rank(format!("compte {}", sample.account)),
                network: rank(format!("réseau {}", sample.network)),
                published: sample.at,
                week: path.known.and_then(|_| path.level(WEEK)),
                path,
            }
        })
        .collect()
}

/// La prévision du post de rang `rank`, âgé de `age`.
fn forecast(
    tracks: &[Track],
    replays: &[Vec<Outcome>],
    at: (usize, i64),
    now: i64,
) -> Option<Forecast> {
    let (rank, age) = at;
    let track = tracks.get(rank)?;
    let level = track.path.level(age)?;
    let span = log_age(WEEK) - log_age(age);
    let slope = track.path.slope(age);
    let seen = backtest::seen(tracks, age);
    let references = backtest::records(tracks, &seen, track.network, (now, rank));
    let fit = Fit::new(&references, span);
    let growth = fit.as_ref().map_or_else(
        || slope.unwrap_or(0.0).max(0.0) * span,
        |fit| fit.growth(track.account, slope),
    );
    let center = level + growth;
    let place = GRID.iter().rposition(|hours| hours * HOUR <= age)?;
    let errors = backtest::errors(tracks, replays.get(place)?, track, now);
    let band = fit.and(backtest::range(&errors));
    let basis = match band {
        None => Basis::Wide,
        Some(_) if own(tracks, replays.get(place)?, track) => Basis::Account,
        Some(_) => Basis::Network,
    };
    let (centile, start) = start::start(tracks, track, age).unzip();
    Some(Forecast {
        age,
        views: center.exp(),
        range: band.map(|(low, high)| ((center + low).exp(), (center + high).exp())),
        basis,
        centile,
        start: start.flatten(),
    })
}

/// Vrai si le compte de `track` a assez d'erreurs pour sa propre
/// fourchette.
fn own(tracks: &[Track], outcomes: &[Outcome], track: &Track) -> bool {
    let mine = outcomes
        .iter()
        .filter(|o| {
            tracks
                .get(o.track)
                .is_some_and(|t| t.account == track.account)
        })
        .count();
    mine >= backtest::ERRORS
}

/// La justesse des prévisions rejouées à `hours`.
fn check(hours: i64, outcomes: &[Outcome]) -> Check {
    let errors: Vec<f64> = outcomes.iter().map(|o| o.error.abs()).collect();
    let framed: Vec<bool> = outcomes.iter().filter_map(|o| o.inside).collect();
    Check {
        hours,
        posts: outcomes.len(),
        error: median(&errors),
        framed: framed.len(),
        inside: framed.iter().filter(|inside| **inside).count(),
    }
}
