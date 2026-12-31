//! Du cyrillique vers le latin : une lettre après l'autre, sans ambiguïté,
//! sauf la casse d'un digraphe capital. `Љ` s'écrit `LJ` dans un mot en
//! capitales et `Lj` sinon ; c'est la lettre qui suit qui le dit, la lettre
//! qui précède à défaut, et un `Љ` seul est `Lj`.

use super::table;

/// `text` en alphabet latin ; ce qui n'est pas une lettre cyrillique serbe
/// passe tel quel.
pub(super) fn from_cyrillic(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (index, &letter) in chars.iter().enumerate() {
        match table::latin(letter) {
            None => out.push(letter),
            Some((latin, false)) => out.push_str(latin),
            Some((latin, true)) => push_capital(&mut out, latin, in_capitals(&chars, index)),
        }
    }
    out
}

/// La lettre voisine de `chars[index]` est-elle une capitale ? Celle qui
/// suit décide ; à défaut, celle qui précède ; sans voisine, non.
fn in_capitals(chars: &[char], index: usize) -> bool {
    let next = chars.get(index + 1).filter(|letter| letter.is_alphabetic());
    let previous = || {
        index
            .checked_sub(1)
            .and_then(|before| chars.get(before))
            .filter(|letter| letter.is_alphabetic())
    };
    next.or_else(previous)
        .is_some_and(|letter| letter.is_uppercase())
}

/// `lj` → `LJ` si `all_caps`, `Lj` sinon ; une lettre simple est en
/// capitale dans les deux cas.
fn push_capital(out: &mut String, latin: &str, all_caps: bool) {
    for (position, letter) in latin.chars().enumerate() {
        if position == 0 || all_caps {
            out.extend(letter.to_uppercase());
        } else {
            out.push(letter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capital_digraph_follows_the_case_of_the_next_letter() {
        assert_eq!(from_cyrillic("Љубљана"), "Ljubljana");
        assert_eq!(from_cyrillic("ЉУБЉАНА"), "LJUBLJANA");
        assert_eq!(from_cyrillic("Његош"), "Njegoš");
        assert_eq!(from_cyrillic("ЊЕГОШ"), "NJEGOŠ");
        assert_eq!(from_cyrillic("Џак"), "Džak");
        assert_eq!(from_cyrillic("ЏАК"), "DŽAK");
    }

    #[test]
    fn a_capital_digraph_at_the_end_of_a_word_follows_the_previous_letter() {
        assert_eq!(from_cyrillic("ПЕТЉ"), "PETLJ");
        assert_eq!(from_cyrillic("Петљ"), "Petlj");
        assert_eq!(from_cyrillic("ПЕТЉ 1"), "PETLJ 1");
    }

    #[test]
    fn a_lone_capital_digraph_is_in_title_case() {
        assert_eq!(from_cyrillic("Љ"), "Lj");
        assert_eq!(from_cyrillic("1Њ1"), "1Nj1");
        assert_eq!(from_cyrillic("Џ."), "Dž.");
    }

    #[test]
    fn the_whole_azbuka_reads_in_order() {
        assert_eq!(
            from_cyrillic("абвгдђежзијклљмнњопрстћуфхцчџш"),
            "abvgdđežzijklljmnnjoprstćufhcčdžš"
        );
        assert_eq!(
            from_cyrillic("АБВГДЂЕЖЗИЈКЛЉМНЊОПРСТЋУФХЦЧЏШ"),
            "ABVGDĐEŽZIJKLLJMNNJOPRSTĆUFHCČDŽŠ"
        );
    }

    #[test]
    fn what_is_not_a_serbian_letter_passes_through() {
        assert_eq!(from_cyrillic("Ыы Ёё Щщ — 42, x/y!"), "Ыы Ёё Щщ — 42, x/y!");
        assert_eq!(from_cyrillic(""), "");
    }
}
