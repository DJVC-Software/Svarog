//! Ce que les graphiques écrivent (SV-425) : les jours à la française
//! (« mar. 22 déc. ») et chaque mesure, son nom et sa valeur. Les nombres
//! passent par `figures.rs`.

use super::figures;
use crate::buffer::{Day, Measure};

/// Les jours de la semaine, du dimanche au samedi.
const WEEKDAYS: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
/// Les mois, abrégés comme l'Imprimerie nationale les abrège.
const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

/// Le jour en entier : « mar. 22 déc. ».
pub(super) fn day(day: &Day) -> String {
    let weekday = WEEKDAYS.get(usize::from(day.weekday)).unwrap_or(&"");
    format!("{weekday} {}", short(day))
}

/// Le jour sur un axe : « 22 déc. ».
pub(super) fn short(day: &Day) -> String {
    let month = usize::try_from(day.date.month - 1)
        .ok()
        .and_then(|month| MONTHS.get(month))
        .unwrap_or(&"");
    format!("{} {month}", day.date.day)
}

/// Le nom d'une mesure, tel que son bouton le montre.
pub(super) const fn name(measure: Measure) -> &'static str {
    match measure {
        Measure::Views => "Vues",
        Measure::Reactions => "Réactions",
        Measure::Comments => "Commentaires",
        Measure::Shares => "Partages",
        Measure::Engagement => "Engagement",
    }
}

/// Une valeur de `measure` avec son unité : « 12 345 vues »,
/// « 4,2 % d'engagement ».
pub(super) fn amount(measure: Measure, value: f64) -> String {
    let unit = match measure {
        Measure::Views => "vues",
        Measure::Reactions => "réactions",
        Measure::Comments => "commentaires",
        Measure::Shares => "partages",
        Measure::Engagement => return format!("{} d'engagement", figures::percent(value)),
    };
    format!("{} {unit}", figures::count(value))
}

/// Une graduation de l'axe des valeurs : « 12 000 », « 1,5 M », « 2,5 % ».
pub(super) fn tick(measure: Measure, value: f64) -> String {
    if measure == Measure::Engagement {
        let text = format!("{value:.1}").replace('.', ",");
        let text = text.strip_suffix(",0").unwrap_or(&text).to_owned();
        return format!("{text}\u{a0}%");
    }
    if value >= 1_000_000.0 {
        let text = format!("{:.1}", value / 1_000_000.0).replace('.', ",");
        return format!("{}\u{a0}M", text.strip_suffix(",0").unwrap_or(&text));
    }
    figures::count(value)
}

#[cfg(test)]
mod tests {
    use super::{amount, day, tick};
    use crate::buffer::paris::Civil;
    use crate::buffer::{Day, Measure};

    fn tuesday() -> Day {
        Day {
            start: 0,
            date: Civil {
                year: 2026,
                month: 12,
                day: 22,
                hour: 0,
                minute: 0,
            },
            weekday: 2,
        }
    }

    #[test]
    fn a_day_is_written_the_french_way() {
        assert_eq!(day(&tuesday()), "mar. 22 déc.");
    }

    #[test]
    fn an_amount_carries_its_unit() {
        assert_eq!(amount(Measure::Views, 12_345.0), "12\u{a0}345 vues");
        assert_eq!(amount(Measure::Engagement, 4.24), "4,2\u{a0}% d'engagement");
    }

    #[test]
    fn ticks_stay_short() {
        assert_eq!(tick(Measure::Views, 12_000.0), "12\u{a0}000");
        assert_eq!(tick(Measure::Views, 1_500_000.0), "1,5\u{a0}M");
        assert_eq!(tick(Measure::Views, 2_000_000.0), "2\u{a0}M");
        assert_eq!(tick(Measure::Engagement, 2.5), "2,5\u{a0}%");
        assert_eq!(tick(Measure::Engagement, 4.0), "4\u{a0}%");
    }
}
