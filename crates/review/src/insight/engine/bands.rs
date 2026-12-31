//! Les tranches de la durée et de la cadence des coupes (SV-436), que
//! les posts portent comme facteurs et qu'un brouillon reprend (SV-463) :
//! une seule table, pour que le brouillon se décrive avec les mêmes
//! niveaux que les posts.

/// Les tranches de durée : leur borne basse, en secondes, et leur nom.
pub(crate) const DURATIONS: [(f64, &str); 5] = [
    (0.0, "moins de 15 s"),
    (15.0, "15 à 30 s"),
    (30.0, "30 à 60 s"),
    (60.0, "1 à 3 min"),
    (180.0, "plus de 3 min"),
];
/// Les tranches de cadence : leur borne basse, en coupes par minute.
pub(crate) const CUTS: [(f64, &str); 4] = [
    (0.0, "moins de 10 coupes/min"),
    (10.0, "10 à 20 coupes/min"),
    (20.0, "20 à 40 coupes/min"),
    (40.0, "plus de 40 coupes/min"),
];

/// Le nom de la tranche de `table` où tombe `value` : la dernière dont
/// la borne basse ne la dépasse pas, la première en deçà de toutes.
pub(crate) fn band(table: &[(f64, &'static str)], value: f64) -> &'static str {
    let found = table.iter().rev().find(|(low, _)| value >= *low);
    found.or(table.first()).map_or("", |(_, name)| name)
}

/// La borne haute de la tranche `rank` de `table` ; rien pour la
/// dernière.
pub(crate) fn upper(table: &[(f64, &'static str)], rank: usize) -> Option<f64> {
    table.get(rank + 1).map(|(low, _)| *low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_falls_in_the_band_whose_floor_it_reaches() {
        assert_eq!(band(&DURATIONS, 14.9), "moins de 15 s");
        assert_eq!(band(&DURATIONS, 15.0), "15 à 30 s");
        assert_eq!(band(&DURATIONS, 600.0), "plus de 3 min");
        assert_eq!(band(&CUTS, 25.0), "20 à 40 coupes/min");
        assert_eq!(upper(&CUTS, 1), Some(20.0));
        assert_eq!(upper(&CUTS, 3), None);
    }
}
