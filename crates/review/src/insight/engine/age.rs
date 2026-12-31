//! Comparer à âge égal (SV-457) : les vues d'un post à J+7, lues dans
//! l'histoire de ses relevés (SV-435). Un post de deux jours n'a pas fini
//! sa carrière ; le comparer à un post de deux mois biaiserait vers le bas
//! tout ce qui est récent, et donc tout ce qu'on vient d'adopter.
//!
//! Les vues s'interpolent **en log** : `ln V` est linéaire en `ln t` entre
//! deux relevés, comme une loi de puissance (Szabo et Huberman, 2010).

/// Une heure.
const HOUR: i64 = 3_600;
/// L'âge auquel tous les posts se comparent.
pub(crate) const WEEK: i64 = 7 * 24 * HOUR;
/// En deçà, un post est trop récent pour qu'on dise ses vues à J+7.
pub(crate) const YOUNGEST: i64 = 72 * HOUR;

/// Les vues d'un post relevées à un instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reading {
    pub at: i64,
    pub views: f64,
}

/// Comment ses vues à J+7 ont été obtenues.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Maturity {
    /// Relevé avant et après J+7 : interpolées.
    #[default]
    Measured,
    /// Plus jeune que sept jours, ou plus relevé depuis : prévues (SV-459),
    /// ou prolongées par la pente récente du post sans posts pour prévoir.
    Projected,
    /// Relevé pour la première fois après J+7 : ramenées par la pente des
    /// premiers relevés, ou prises telles quelles s'il n'y en a qu'un.
    Late,
    /// Moins de 72 h : hors des constats.
    TooRecent,
}

/// Les vues à J+7 d'un post publié à `published`, relevé par `readings`
/// (dans l'ordre), à l'instant `now`, `foreseen` ses vues à J+7 prévues
/// (SV-459) ; rien s'il est trop récent ou n'a jamais été vu avec des vues.
pub(crate) fn at_week(
    published: i64,
    readings: &[Reading],
    (now, foreseen): (i64, Option<f64>),
) -> (Option<f64>, Maturity) {
    if now - published < YOUNGEST {
        return (None, Maturity::TooRecent);
    }
    // (ln âge, ln vues) : une loi de puissance devient une droite.
    let seen: Vec<(f64, f64)> = readings
        .iter()
        .filter(|reading| reading.at > published && reading.views > 0.0)
        .map(|reading| (log_age(reading.at - published), reading.views.ln()))
        .collect();
    let week = log_age(WEEK);
    let before = seen.iter().rev().find(|(age, _)| *age <= week);
    let after = seen.iter().find(|(age, _)| *age >= week);
    let (views, maturity) = match (before, after) {
        (Some(low), Some(high)) => (line(*low, *high, week), Maturity::Measured),
        (Some(last), None) => (
            foreseen.map_or_else(|| forward(&seen, *last, week), f64::ln),
            Maturity::Projected,
        ),
        (None, Some(first)) => (backward(&seen, *first, week), Maturity::Late),
        (None, None) => return (None, Maturity::Late),
    };
    (Some(views.exp()), maturity)
}

/// `ln V` à `week` sur la droite qui passe par `a` et `b`.
fn line(a: (f64, f64), b: (f64, f64), week: f64) -> f64 {
    if (b.0 - a.0).abs() < f64::EPSILON {
        return a.1;
    }
    a.1 + (b.1 - a.1) * (week - a.0) / (b.0 - a.0)
}

/// Prolonge le dernier relevé `last` jusqu'à J+7 par la pente depuis le
/// relevé le plus proche de la moitié de son âge (Pinto et al., 2013) :
/// seulement sans prévision, faute de posts terminés sur le réseau.
/// Une pente négative (vues retirées) compte pour nulle.
fn forward(seen: &[(f64, f64)], last: (f64, f64), week: f64) -> f64 {
    let half = last.0 - std::f64::consts::LN_2;
    let early = seen
        .iter()
        .rev()
        .find(|(age, _)| *age <= half)
        .or_else(|| seen.first())
        .copied()
        .unwrap_or(last);
    last.1 + slope(early, last) * (week - last.0)
}

/// Ramène le premier relevé `first`, d'après J+7, à J+7 par la pente des
/// deux premiers relevés.
fn backward(seen: &[(f64, f64)], first: (f64, f64), week: f64) -> f64 {
    let next = seen.get(1).copied().unwrap_or(first);
    first.1 + slope(first, next) * (week - first.0)
}

fn slope(a: (f64, f64), b: (f64, f64)) -> f64 {
    if (b.0 - a.0).abs() < f64::EPSILON {
        return 0.0;
    }
    ((b.1 - a.1) / (b.0 - a.0)).max(0.0)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "un âge en secondes tient dans un f64"
)]
fn log_age(seconds: i64) -> f64 {
    (seconds.max(1) as f64).ln()
}
