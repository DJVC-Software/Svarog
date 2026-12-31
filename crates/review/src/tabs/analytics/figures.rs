//! Les chiffres de l'onglet Analytique écrits à la française (SV-370) :
//! espace insécable entre les milliers, virgule décimale, signe de la
//! tendance. Seul endroit où un compteur devient du texte.

/// L'espace insécable, entre les milliers : l'espace fine (U+202F)
/// manque à bien des polices du système, que la fenêtre prend telles quelles.
const SPACE: char = '\u{a0}';

/// Un compteur, arrondi à l'unité : « 12 345 ».
pub(crate) fn count(value: f64) -> String {
    let rounded = format!("{:.0}", value.max(0.0));
    let mut grouped = String::new();
    for (index, digit) in rounded.chars().enumerate() {
        if index > 0 && (rounded.len() - index) % 3 == 0 {
            grouped.push(SPACE);
        }
        grouped.push(digit);
    }
    grouped
}

/// Un pourcentage, à une décimale : « 4,2 % ».
pub(super) fn percent(value: f64) -> String {
    format!("{value:.1}{SPACE}%").replace('.', ",")
}

/// Un score, arrondi à l'unité.
pub(super) fn score(value: f64) -> String {
    format!("{value:.0}")
}

/// Une tendance, signée, arrondie au pour cent : « +12 % », « −5 % » ;
/// un tiret si les deux périodes n'ont pas de quoi la dire.
pub(super) fn trend(value: Option<f64>) -> String {
    let Some(value) = value else {
        return "—".to_owned();
    };
    let rounded = value.round();
    let sign = if rounded > 0.0 {
        "+"
    } else if rounded < 0.0 {
        "−"
    } else {
        ""
    };
    format!("{sign}{:.0}{SPACE}%", rounded.abs())
}

#[cfg(test)]
mod tests {
    use super::{count, percent, trend};

    #[test]
    fn counts_group_thousands_with_a_space() {
        assert_eq!(count(0.0), "0");
        assert_eq!(count(999.4), "999");
        assert_eq!(count(1_234_567.0), "1\u{a0}234\u{a0}567");
    }

    #[test]
    fn percentages_take_a_decimal_comma() {
        assert_eq!(percent(4.24), "4,2\u{a0}%");
    }

    #[test]
    fn a_trend_is_signed_and_dashed_when_unknown() {
        assert_eq!(trend(Some(12.4)), "+12\u{a0}%");
        assert_eq!(trend(Some(-5.0)), "−5\u{a0}%");
        assert_eq!(trend(Some(0.2)), "0\u{a0}%");
        assert_eq!(trend(None), "—");
    }
}
