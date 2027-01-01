//! Les versions du catalogue comparées nombre par nombre : `0.10.0` vient
//! après `0.9.3`, ce qu'une comparaison de textes dirait à l'envers.

use std::cmp::Ordering;

/// La version de Svarog qui tourne, celle du workspace.
pub const SVAROG: &str = env!("CARGO_PKG_VERSION");

/// Les nombres de `text`, `1.2.3` ; ce qui suit un `-` ou un `+` (pré-version,
/// construction) est laissé. Aucun si un morceau n'est pas un nombre.
pub(crate) fn numbers(text: &str) -> Option<Vec<u64>> {
    let core = text.split(['-', '+']).next().unwrap_or_default();
    core.split('.').map(|part| part.parse().ok()).collect()
}

/// L'ordre de `a` et `b`, les morceaux absents comptés pour zéro :
/// `1.2` et `1.2.0` sont la même version.
fn order(a: &[u64], b: &[u64]) -> Ordering {
    let width = a.len().max(b.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..width)
        .map(|i| at(a, i).cmp(&at(b, i)))
        .find(|order| order.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// Vrai si `offered` est plus récente que `installed`. Une version qui ne
/// se lit pas en nombres n'a pas d'ordre : elle est dite à jour tant que
/// les deux textes sont égaux.
#[must_use]
pub(crate) fn newer(offered: &str, installed: &str) -> bool {
    match (numbers(offered), numbers(installed)) {
        (Some(a), Some(b)) => order(&a, &b).is_gt(),
        _ => offered != installed,
    }
}

/// Vrai si Svarog `have` est au moins en `needs`.
#[must_use]
pub(crate) fn reaches(have: &str, needs: &str) -> bool {
    match (numbers(have), numbers(needs)) {
        (Some(a), Some(b)) => order(&a, &b).is_ge(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{newer, reaches};

    #[test]
    fn versions_compare_number_by_number() {
        assert!(newer("0.10.0", "0.9.3"));
        assert!(!newer("0.9.3", "0.10.0"));
        assert!(!newer("1.2", "1.2.0"));
        assert!(newer("1.2.1-rc1", "1.2.0"));
    }

    #[test]
    fn an_unreadable_version_is_up_to_date_only_when_equal() {
        assert!(!newer("maison", "maison"));
        assert!(newer("0.1.0", "maison"));
    }

    #[test]
    fn svarog_reaches_a_minimum_at_or_below_it() {
        assert!(reaches("0.3.0", "0.3.0"));
        assert!(reaches("0.3.1", "0.3"));
        assert!(!reaches("0.2.9", "0.3.0"));
        assert!(!reaches("0.3.0", "trois"));
    }
}
