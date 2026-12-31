//! Les valeurs d'une cellule d'export (SV-440), écrites à l'anglaise ou à
//! la française selon la langue du compte : « 1 234 », « 1,234 »,
//! « 12,5 % », « 0:45 », « 0:00:45 », « 45 s » ; et les dates, « 2026-12-03 »,
//! « 03/12/2026 », « Dec 3, 2026 » ou « 3 déc. 2026 ».

use crate::buffer::paris::{Civil, from_paris};

/// Les mois, par le début de leur nom en anglais et en français, sans
/// accent ; les plus longs d'abord, « juin » et « juil » avant « jun » et
/// « jul ».
const MONTHS: [(&str, i64); 18] = [
    ("juin", 6),
    ("juil", 7),
    ("jan", 1),
    ("feb", 2),
    ("fev", 2),
    ("mar", 3),
    ("apr", 4),
    ("avr", 4),
    ("may", 5),
    ("mai", 5),
    ("jun", 6),
    ("jul", 7),
    ("aug", 8),
    ("aou", 8),
    ("sep", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
];

/// Le nombre que `cell` écrit, durée comprise (en secondes) ; rien pour
/// une cellule vide ou un tiret.
pub(super) fn number(cell: &str) -> Option<f64> {
    let kept: String = cell
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '%' | '\u{a0}' | '\u{202f}' | '+'))
        .collect();
    let kept = kept.trim_end_matches("sec").trim_end_matches('s');
    if kept.contains(':') {
        return clock(kept);
    }
    let (commas, dots) = (kept.matches(',').count(), kept.matches('.').count());
    let plain = match (commas, dots) {
        (0, 0 | 1) => kept.to_owned(),
        (0, _) => kept.replace('.', ""),
        (1, 0) if thousands(kept) => kept.replace(',', ""),
        (1, 0) => kept.replace(',', "."),
        (_, 0) => kept.replace(',', ""),
        // Les deux : le dernier est la virgule décimale.
        _ if kept.rfind(',') > kept.rfind('.') => kept.replace('.', "").replace(',', "."),
        _ => kept.replace(',', ""),
    };
    plain.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Vrai si la seule virgule de `text` sépare des milliers : trois
/// chiffres après elle, et pas de zéro seul avant (« 0,125 » est
/// décimal).
fn thousands(text: &str) -> bool {
    let Some((before, after)) = text.split_once(',') else {
        return false;
    };
    after.len() == 3 && after.chars().all(|c| c.is_ascii_digit()) && before != "0"
}

/// Une durée `m:ss` ou `h:mm:ss`, en secondes.
fn clock(text: &str) -> Option<f64> {
    let mut seconds = 0.0;
    for part in text.split(':') {
        seconds = seconds * 60.0 + part.replace(',', ".").parse::<f64>().ok()?;
    }
    Some(seconds)
}

/// Les instants que `cell` peut dire, à midi à Paris quand l'heure n'est
/// pas écrite : deux quand le jour et le mois peuvent s'échanger
/// (« 03/12/2026 »), un sinon, aucun si ce n'est pas une date.
pub(super) fn dates(cell: &str) -> Vec<i64> {
    let words = words(&fold(cell));
    let numbers: Vec<i64> = words.iter().filter_map(|w| w.parse().ok()).collect();
    // « mardi » commence comme « mars ».
    let month = words
        .iter()
        .filter(|word| *word != "mardi")
        .find_map(|word| MONTHS.iter().find(|(name, _)| word.starts_with(name)));
    let days = match (month, numbers.as_slice()) {
        (Some((_, month)), [a, b, ..]) => {
            let (day, year) = if *a > 31 { (*b, *a) } else { (*a, *b) };
            vec![(year, *month, day)]
        }
        (None, [year, month, day, ..]) if *year > 31 => vec![(*year, *month, *day)],
        (None, [a, b, year, ..]) if *year > 31 => vec![(*year, *b, *a), (*year, *a, *b)],
        _ => Vec::new(),
    };
    days.into_iter()
        .filter(|(year, month, day)| {
            (1..=12).contains(month) && (1..=31).contains(day) && *year > 1_970
        })
        .map(|(year, month, day)| {
            from_paris(Civil {
                year,
                month,
                day,
                hour: 12,
                minute: 0,
            })
        })
        .collect()
}

/// Les suites de chiffres et les suites de lettres de `text` :
/// « 03T18:04 » donne « 03 », « t », « 18 » et « 04 ».
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut last = None;
    for c in text.chars() {
        let class = if c.is_ascii_digit() {
            Some(true)
        } else if c.is_alphabetic() {
            Some(false)
        } else {
            None
        };
        match (class, words.last_mut()) {
            (None, _) => {}
            (Some(_), Some(word)) if class == last => word.push(c),
            (Some(_), _) => words.push(c.to_string()),
        }
        last = class;
    }
    words
}

/// `text` en minuscules, sans accents : ce qui sert à comparer des
/// libellés, des titres et des noms de mois.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'û' | 'ù' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{dates, number};
    use crate::buffer::paris::{Civil, from_paris};

    #[test]
    fn numbers_are_read_in_english_and_french_writing() {
        let cases = [
            ("1 234", 1_234.0),
            ("1\u{a0}234", 1_234.0),
            ("1,234", 1_234.0),
            ("1,234,567", 1_234_567.0),
            ("12,5 %", 12.5),
            ("0,125", 0.125),
            ("1.234,5", 1_234.5),
            ("1,234.5", 1_234.5),
            ("12.5%", 12.5),
            ("45 s", 45.0),
            ("6,2", 6.2),
        ];
        for (cell, value) in cases {
            assert_eq!(number(cell), Some(value), "{cell}");
        }
        assert_eq!(number(""), None);
        assert_eq!(number("—"), None);
    }

    #[test]
    fn durations_are_read_in_seconds() {
        assert_eq!(number("0:45"), Some(45.0));
        assert_eq!(number("1:05"), Some(65.0));
        assert_eq!(number("0:01:02"), Some(62.0));
        assert_eq!(number("38"), Some(38.0));
    }

    fn noon(year: i64, month: i64, day: i64) -> i64 {
        from_paris(Civil {
            year,
            month,
            day,
            hour: 12,
            minute: 0,
        })
    }

    #[test]
    fn dates_are_read_in_their_usual_writings() {
        let day = noon(2027, 1, 15);
        for cell in [
            "2027-01-15",
            "2027-01-15 09:00:00",
            "2027-01-15T08:00:00Z",
            "Jan 15, 2027",
            "15 janv. 2027",
            "15 janvier 2027",
            "vendredi 15 janvier 2027",
            "15/01/2027",
        ] {
            assert_eq!(dates(cell), [day], "{cell}");
        }
        assert_eq!(dates("mardi 3 décembre 2026"), [noon(2026, 12, 3)]);
        assert_eq!(dates("Views"), Vec::<i64>::new());
    }

    #[test]
    fn a_day_and_month_that_may_swap_give_both_dates() {
        assert_eq!(dates("03/12/2026"), [noon(2026, 12, 3), noon(2026, 3, 12)]);
    }
}
