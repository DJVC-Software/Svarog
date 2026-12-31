//! La table officielle du serbe : trente lettres, chacune dans les deux
//! alphabets, en minuscules. Les capitales s'en déduisent par la casse
//! Unicode, dans les deux sens ; le seul cas qui ne s'en déduit pas — `Lj`
//! ou `LJ` pour `Љ` — est l'affaire de `latin.rs`.

use std::iter;

/// Chaque lettre cyrillique et sa forme latine, dans l'ordre de l'azbuka.
const LETTERS: [(char, &str); 30] = [
    ('а', "a"),
    ('б', "b"),
    ('в', "v"),
    ('г', "g"),
    ('д', "d"),
    ('ђ', "đ"),
    ('е', "e"),
    ('ж', "ž"),
    ('з', "z"),
    ('и', "i"),
    ('ј', "j"),
    ('к', "k"),
    ('л', "l"),
    ('љ', "lj"),
    ('м', "m"),
    ('н', "n"),
    ('њ', "nj"),
    ('о', "o"),
    ('п', "p"),
    ('р', "r"),
    ('с', "s"),
    ('т', "t"),
    ('ћ', "ć"),
    ('у', "u"),
    ('ф', "f"),
    ('х', "h"),
    ('ц', "c"),
    ('ч', "č"),
    ('џ', "dž"),
    ('ш', "š"),
];

/// La forme latine de `cyrillic`, en minuscules, et si `cyrillic` est une
/// capitale ; `None` hors de l'alphabet serbe.
pub(super) fn latin(cyrillic: char) -> Option<(&'static str, bool)> {
    LETTERS.iter().find_map(|&(lower, latin)| {
        if cyrillic == lower {
            Some((latin, false))
        } else if lower.to_uppercase().eq(iter::once(cyrillic)) {
            Some((latin, true))
        } else {
            None
        }
    })
}

/// La lettre cyrillique, en minuscule, dont `latin` — une lettre ou un
/// digraphe, quelle que soit sa casse — est la forme latine ; `None` hors
/// de l'alphabet serbe.
pub(super) fn cyrillic(latin: &[char]) -> Option<char> {
    let lowered = || latin.iter().flat_map(|letter| letter.to_lowercase());
    LETTERS
        .iter()
        .find_map(|&(cyrillic, lower)| lower.chars().eq(lowered()).then_some(cyrillic))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Le contenu de la table est gardé par les alphabets entiers de
    // `latin.rs` et `cyrillic.rs` ; ici, seule la déduction des capitales.
    #[test]
    fn a_capital_is_found_through_its_lowercase_entry_in_both_directions() {
        assert_eq!(latin('а'), Some(("a", false)));
        assert_eq!(latin('А'), Some(("a", true)));
        assert_eq!(latin('ђ'), Some(("đ", false)));
        assert_eq!(latin('Ђ'), Some(("đ", true)));
        assert_eq!(latin('Џ'), Some(("dž", true)));
        assert_eq!(cyrillic(&['đ']), Some('ђ'));
        assert_eq!(cyrillic(&['Đ']), Some('ђ'));
        for digraph in [['d', 'ž'], ['D', 'ž'], ['D', 'Ž'], ['d', 'Ž']] {
            assert_eq!(cyrillic(&digraph), Some('џ'), "{digraph:?}");
        }
    }

    #[test]
    fn a_letter_outside_the_alphabet_is_not_found() {
        for foreign in ['ы', 'я', 'ё', 'щ', 'x', 'w', 'q', 'y', 'é', '1', ' '] {
            assert_eq!(latin(foreign), None, "{foreign}");
            assert_eq!(cyrillic(&[foreign]), None, "{foreign}");
        }
        assert_eq!(cyrillic(&['l', 'a']), None, "« la » n'est pas un digraphe");
        assert_eq!(cyrillic(&[]), None);
    }
}
