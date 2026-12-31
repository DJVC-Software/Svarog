//! La référence d'un compte après une rupture : la médiane des posts
//! précédents **du même régime** ; tant que le régime en a moins de trois,
//! l'ordinaire du régime d'avant, multiplié par l'écart des deux.

use super::super::relative::{FLOOR, WINDOW};
use super::super::stats::median;
use super::{Cause, SPAN};

/// L'écart d'ordinaire de chaque rupture de `starts` dans la série
/// `views` : la médiane des [`SPAN`] premiers posts du régime rapportée à
/// celle des [`SPAN`] derniers du régime d'avant.
pub(super) fn factors(views: &[f64], starts: &[(usize, Cause)]) -> Vec<f64> {
    let bounds = bounds(views.len(), starts);
    bounds
        .windows(3)
        .map(|run| {
            let (before, start, end) = (run[0], run[1], run[2]);
            let old = &views[before.max(start.saturating_sub(SPAN))..start];
            let new = &views[start..end.min(start + SPAN)];
            match (median(old), median(new)) {
                (Some(old), Some(new)) if old > 0.0 => new / old,
                _ => 1.0,
            }
        })
        .collect()
}

/// La performance relative de chaque post de `views`, face à son régime.
pub(super) fn relative(
    views: &[f64],
    starts: &[(usize, Cause)],
    factors: &[f64],
) -> Vec<Option<f64>> {
    let bounds = bounds(views.len(), starts);
    (0..views.len())
        .map(|place| {
            // Le régime du post : le dernier qui commence avant lui.
            let regime = bounds.iter().rposition(|start| *start <= place)?;
            let start = bounds[regime];
            let reference = reference(views, (start, place)).or_else(|| {
                let before = *bounds.get(regime.checked_sub(1)?)?;
                let factor = factors.get(regime.checked_sub(1)?)?;
                reference(views, (before, start)).map(|old| old * factor)
            })?;
            (reference > 0.0).then(|| views[place] / reference)
        })
        .collect()
}

/// La médiane des [`WINDOW`] posts d'avant `place` depuis `start`, s'il y
/// en a au moins [`FLOOR`].
fn reference(views: &[f64], (start, place): (usize, usize)) -> Option<f64> {
    let before = &views[start.max(place.saturating_sub(WINDOW))..place];
    (before.len() >= FLOOR).then(|| median(before)).flatten()
}

/// 0, les débuts des régimes, puis la fin de la série.
fn bounds(len: usize, starts: &[(usize, Cause)]) -> Vec<usize> {
    [0].into_iter()
        .chain(starts.iter().map(|(start, _)| *start))
        .chain([len])
        .collect()
}
