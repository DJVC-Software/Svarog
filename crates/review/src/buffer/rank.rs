//! Le score, la tendance et l'ordre du classement (SV-370), tels que
//! l'accueil du site les calcule.
//!
//! **Le score se mesure au réseau** : un compte `tiktok` et un compte
//! `instagram` n'ont pas les mêmes vues, et les comparer entre eux ne dirait
//! rien. 100 est le compte médian de son réseau, moitié sur les vues par
//! post, moitié sur l'engagement.

use std::collections::HashMap;

use super::board::Line;
use super::harvest::Harvest;

/// Donne à chaque ligne qui a des posts son score dans son réseau.
pub(crate) fn score(lines: &mut [Line]) {
    let mut views: HashMap<String, Vec<f64>> = HashMap::new();
    let mut engagement: HashMap<String, Vec<f64>> = HashMap::new();
    for line in lines.iter().filter(|line| line.harvest.posts > 0) {
        let network = &line.account.network;
        let harvest = &line.harvest;
        views
            .entry(network.clone())
            .or_default()
            .push(harvest.views_per_post());
        engagement
            .entry(network.clone())
            .or_default()
            .push(harvest.engagement());
    }
    let median_of = |of: &HashMap<String, Vec<f64>>, network: &str| {
        of.get(network).map_or(0.0, |values| median(values))
    };
    for line in lines.iter_mut().filter(|line| line.harvest.posts > 0) {
        let network = line.account.network.as_str();
        let by_views = ratio(line.harvest.views_per_post(), median_of(&views, network));
        let by_engagement = ratio(line.harvest.engagement(), median_of(&engagement, network));
        line.score = 50.0 * (by_views + by_engagement);
    }
}

/// L'évolution des vues par post de `previous` à `current`, en
/// pourcentage : une période où l'on a moins publié ne passe pas pour une
/// baisse d'intérêt. Aucune si l'une des deux périodes n'a rien à dire.
pub(crate) fn trend(current: &Harvest, previous: &Harvest) -> Option<f64> {
    let before = previous.views_per_post();
    (current.posts > 0 && before > 0.0).then(|| (current.views_per_post() / before - 1.0) * 100.0)
}

/// Le classement : les comptes actifs par score décroissant, puis ceux
/// sans post, puis les déconnectés ; à égalité, par nom.
pub(crate) fn order(lines: &mut [Line]) {
    lines.sort_by(|a, b| {
        a.rank()
            .cmp(&b.rank())
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.account.name.cmp(&b.account.name))
    });
}

/// La médiane de `values`, zéro s'il n'y en a pas.
fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    match (
        sorted.get(middle),
        middle.checked_sub(1).and_then(|below| sorted.get(below)),
    ) {
        (None, _) => 0.0,
        (Some(upper), Some(lower)) if sorted.len().is_multiple_of(2) => {
            f64::midpoint(*lower, *upper)
        }
        (Some(middle), _) => *middle,
    }
}

/// `value` rapportée à `reference`, zéro si la référence est nulle.
fn ratio(value: f64, reference: f64) -> f64 {
    if reference > 0.0 {
        value / reference
    } else {
        0.0
    }
}
