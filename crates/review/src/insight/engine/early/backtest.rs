//! Rejouer l'histoire (SV-459) : à un âge `t`, chaque post terminé est
//! prévu **comme il l'aurait été à l'instant `publication + t`**, avec les
//! seuls posts dont les vues à J+7 étaient déjà sues, et sa fourchette
//! tirée des seules erreurs déjà connues. Rien du futur n'entre : c'est ce
//! que l'écran aurait dit ce jour-là.
//!
//! Les erreurs ainsi rangées font aussi l'intervalle des prévisions du
//! moment : la prédiction conforme « split » (Angelopoulos et Bates, 2021),
//! sans hypothèse sur la loi des vues.

use super::super::age::WEEK;
use super::super::stats::as_f64;
use super::fit::{Fit, Record};
use super::path::{Path, log_age};

/// Les erreurs qu'il faut au moins pour dire une fourchette.
pub(super) const ERRORS: usize = 20;
/// La fourchette : 8 fois sur 10.
const LOW: f64 = 0.1;
const HIGH: f64 = 0.9;

/// Un post : les rangs de son compte et de son réseau, sa publication,
/// sa trajectoire et ses vues à J+7 en log, s'il les a.
#[derive(Clone, Debug)]
pub(super) struct Track {
    pub account: usize,
    pub network: usize,
    pub published: i64,
    pub path: Path,
    pub week: Option<f64>,
}

/// Ce que l'histoire rejouée dit d'un post terminé, à un âge.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Outcome {
    pub track: usize,
    /// L'instant où l'erreur s'est sue : celui de ses vues à J+7.
    pub known: i64,
    /// `ln V(J+7)` vraies moins prévues.
    pub error: f64,
    /// Vrai si elles tombaient dans la fourchette d'alors ; rien sans
    /// fourchette.
    pub inside: Option<bool>,
}

/// `ln V` et la pente de chaque post à `age`, lus une fois pour tous les
/// modèles de cet âge.
pub(super) fn seen(tracks: &[Track], age: i64) -> Vec<Option<(f64, Option<f64>)>> {
    tracks
        .iter()
        .map(|track| Some((track.path.level(age)?, track.path.slope(age))))
        .collect()
}

/// Les posts terminés du réseau `network`, vus comme `seen` le dit, sus à
/// `when`, sauf `skip` : la matière d'un modèle.
pub(super) fn records(
    tracks: &[Track],
    seen: &[Option<(f64, Option<f64>)>],
    network: usize,
    (when, skip): (i64, usize),
) -> Vec<Record> {
    tracks
        .iter()
        .zip(seen)
        .enumerate()
        .filter(|(rank, (track, _))| *rank != skip && track.network == network)
        .filter(|(_, (track, _))| track.path.known.is_some_and(|known| known <= when))
        .filter_map(|(_, (track, seen))| {
            let (level, slope) = (*seen)?;
            Some(Record {
                account: track.account,
                growth: track.week? - level,
                slope,
            })
        })
        .collect()
}

/// L'histoire rejouée à `age`, dans l'ordre des prévisions.
pub(super) fn replay(tracks: &[Track], age: i64) -> Vec<Outcome> {
    let span = log_age(WEEK) - log_age(age);
    let seen = seen(tracks, age);
    let mut order: Vec<usize> = (0..tracks.len())
        .filter(|rank| tracks.get(*rank).is_some_and(|t| t.path.known.is_some()))
        .collect();
    order.sort_by_key(|rank| (tracks.get(*rank).map(|t| t.published), *rank));
    let mut outcomes: Vec<Outcome> = Vec::new();
    for rank in order {
        let Some(track) = tracks.get(rank) else {
            continue;
        };
        let when = track.published + age;
        let (Some(Some((level, slope))), Some(week), Some(known)) =
            (seen.get(rank), track.week, track.path.known)
        else {
            continue;
        };
        let references = records(tracks, &seen, track.network, (when, rank));
        let Some(fit) = Fit::new(&references, span) else {
            continue;
        };
        let error = week - level - fit.growth(track.account, *slope);
        let band = range(&errors(tracks, &outcomes, track, when));
        outcomes.push(Outcome {
            track: rank,
            known,
            error,
            inside: band.map(|(low, high)| (low..=high).contains(&error)),
        });
    }
    outcomes
}

/// Les erreurs sues à `when` du compte de `track`, ou de son réseau tant
/// que le compte en a moins de [`ERRORS`].
pub(super) fn errors(tracks: &[Track], outcomes: &[Outcome], track: &Track, when: i64) -> Vec<f64> {
    let known = |outcome: &&Outcome| outcome.known <= when;
    let of = |same: &dyn Fn(&Track) -> bool| -> Vec<f64> {
        outcomes
            .iter()
            .filter(known)
            .filter(|outcome| tracks.get(outcome.track).is_some_and(same))
            .map(|outcome| outcome.error)
            .collect()
    };
    let account = of(&|other| other.account == track.account);
    if account.len() >= ERRORS {
        return account;
    }
    of(&|other| other.network == track.network)
}

/// Les erreurs du 10e et du 90e rang conformes de `errors` ; rien sous
/// [`ERRORS`] erreurs : une fourchette sur dix erreurs serait un chiffre
/// trompeur.
pub(super) fn range(errors: &[f64]) -> Option<(f64, f64)> {
    if errors.len() < ERRORS {
        return None;
    }
    let mut sorted = errors.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = as_f64(sorted.len());
    let rank = |share: f64, up: bool| {
        let place = (n + 1.0) * share;
        let place = if up { place.ceil() } else { place.floor() };
        // Un rang entre 1 et n tient dans un usize.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let place = place.clamp(1.0, n) as usize;
        sorted.get(place - 1).copied()
    };
    Some((rank(LOW, false)?, rank(HIGH, true)?))
}
