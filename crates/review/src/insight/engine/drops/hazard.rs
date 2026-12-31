//! La courbe de rétention lue comme un taux de départ (SV-464) : la part
//! des spectateurs encore là qui part dans la seconde qui suit un instant,
//! `h(t) = 1 − R(t + 1) / R(t)`, et ce qu'on en attend au même endroit.
//!
//! **La pente attendue** est celle que la courbe suit autour de l'instant :
//! la médiane des départs des secondes voisines, de 1,5 à 4,5 s avant et
//! après, celles qui ne touchent pas la seconde regardée. Elle suit la
//! descente propre à la vidéo (rapide au début, lente ensuite) sans
//! demander d'autres courbes du compte, que peu de créateurs auront ; la
//! médiane ne se laisse pas tirer par un pic voisin.
//!
//! **Les bords ne comptent pas** : les deux premières secondes sont celles
//! du défilement et de sa traîne, que la part restée après l'accroche
//! mesure déjà (§12.2 de `moteur.md`), et dont la pente, bien plus raide
//! que celle des secondes voisines d'après, ferait de chacune un
//! décrochage ; les deux dernières, la fin de la vidéo, où tout le monde
//! part.

use svarog_timeline::MomentKind;

use super::super::stats::{as_f64, median};

/// Le voisinage de la pente attendue, en secondes de part et d'autre.
const NEAR: f64 = 1.5;
const FAR: f64 = 4.5;
/// La première seconde qui compte.
const FIRST: usize = 2;
/// Les secondes voisines qu'il faut au moins pour une pente.
const NEIGHBOURS: usize = 3;
/// Un décrochage : au moins deux fois la pente attendue…
const SPIKE: f64 = 2.0;
/// … et au moins trois points de spectateurs partis en une seconde.
const LOST: f64 = 0.03;
/// La pente sous laquelle un départ ne se compare plus : un dixième de
/// point par seconde.
const FLOOR: f64 = 0.001;

/// La part restée à l'instant `t`, en secondes, entre deux points de la
/// courbe ; rien hors de la courbe.
fn share(curve: &[f64], t: f64) -> Option<f64> {
    if !(0.0..=last(curve)?).contains(&t) {
        return None;
    }
    let below = whole(t.floor());
    let low = *curve.get(below)?;
    let high = curve.get(below + 1).copied().unwrap_or(low);
    Some(low + (high - low) * t.fract())
}

/// La part des spectateurs de l'instant `t` partie dans la seconde qui
/// suit ; nulle quand la courbe remonte (un revisionnage).
pub(super) fn departure(curve: &[f64], t: f64) -> Option<f64> {
    let before = share(curve, t).filter(|share| *share > 0.0)?;
    let after = share(curve, t + 1.0)?;
    Some((1.0 - after / before).max(0.0))
}

/// La pente attendue à l'instant `t` : la médiane des départs des secondes
/// voisines ; rien s'il en a moins de trois.
pub(super) fn expected(curve: &[f64], t: f64) -> Option<f64> {
    let span = range(curve)?;
    let around: Vec<f64> = span
        .filter(|second| (NEAR..=FAR).contains(&(as_f64(*second) - t).abs()))
        .filter_map(|second| departure(curve, as_f64(second)))
        .collect();
    (around.len() >= NEIGHBOURS)
        .then(|| median(&around))
        .flatten()
}

/// Vrai si l'instant `t` est dans la part de la courbe qui compte : après
/// les deux premières secondes, avant les deux dernières.
pub(super) fn inside(curve: &[f64], t: f64) -> bool {
    last(curve).is_some_and(|last| (as_f64(FIRST)..=last - 2.0).contains(&t))
}

/// Les secondes entières qui comptent.
pub(super) fn range(curve: &[f64]) -> Option<std::ops::RangeInclusive<usize>> {
    let end = curve.len().checked_sub(3)?;
    (end >= FIRST).then_some(FIRST..=end)
}

/// Un départ au-delà de la pente attendue, à sa seconde.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spike {
    /// La seconde où il commence.
    pub at: f64,
    /// Les spectateurs partis pendant cette seconde, en part de ceux du
    /// début.
    pub lost: f64,
    /// Le départ face à la pente attendue.
    pub excess: f64,
    /// Les gestes du montage de la seconde d'avant à celle-ci.
    pub after: Vec<MomentKind>,
}

/// Les décrochages de `curve` : les secondes où le départ fait au moins
/// deux fois la pente attendue et coûte au moins trois points ; de
/// plusieurs secondes de suite, la plus coûteuse. `moments` dit quels
/// gestes les précèdent.
pub(crate) fn spikes(curve: &[f64], moments: &[(f64, MomentKind)]) -> Vec<Spike> {
    let Some((span, start)) = range(curve).zip(curve.first().copied()) else {
        return Vec::new();
    };
    let mut found: Vec<Spike> = Vec::new();
    for second in span {
        let Some(spike) = spike(curve, as_f64(second), start, moments) else {
            continue;
        };
        match found.last_mut() {
            Some(previous) if spike.at - previous.at <= 1.0 => {
                if spike.lost > previous.lost {
                    *previous = spike;
                }
            }
            _ => found.push(spike),
        }
    }
    found
}

/// Le décrochage de la seconde `t`, s'il y en a un.
fn spike(curve: &[f64], t: f64, start: f64, moments: &[(f64, MomentKind)]) -> Option<Spike> {
    let left = departure(curve, t)?;
    let slope = expected(curve, t)?.max(FLOOR);
    let lost = (share(curve, t)? - share(curve, t + 1.0)?) / start.max(f64::EPSILON);
    if left < SPIKE * slope || lost < LOST {
        return None;
    }
    let mut after: Vec<MomentKind> = (moments.iter())
        .filter(|(at, _)| (t - 1.0..t + 1.0).contains(at))
        .map(|(_, kind)| *kind)
        .collect();
    after.sort();
    after.dedup();
    Some(Spike {
        at: t,
        lost,
        excess: left / slope,
        after,
    })
}

/// La dernière seconde de la courbe.
fn last(curve: &[f64]) -> Option<f64> {
    curve.len().checked_sub(1).map(as_f64)
}

/// `t`, positif et déjà arrondi, en rang.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "t est un instant positif de la courbe, déjà arrondi"
)]
const fn whole(t: f64) -> usize {
    t as usize
}
