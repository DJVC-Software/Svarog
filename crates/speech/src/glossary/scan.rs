//! Où les termes du glossaire se lisent dans un texte.
//!
//! Un terme se lit entre frontières de mots — précédé et suivi d'un
//! caractère qui n'est ni lettre ni chiffre, ou du bord du texte — et sans
//! égard à la casse, lettre à lettre selon Unicode : « svarog » se lit dans
//! « SVAROG, » et pas dans « Svarogov ». Le balayage va de gauche à droite ;
//! à une position, le terme le plus long gagne, le premier de la liste à
//! longueur égale, et la lecture reprend après lui : deux lectures ne se
//! chevauchent jamais. Les plages sont en octets, telles que `str` se
//! découpe. Chaque terme porte une étiquette — le rang de son entrée, sa
//! prononciation — que la lecture rend avec la plage.

use std::ops::Range;

/// Un terme à chercher et ce que sa lecture doit rendre.
pub(super) struct Term<'a, T> {
    pub(super) text: &'a str,
    pub(super) tag: T,
}

/// Une lecture : la plage d'octets du terme dans le texte et l'étiquette
/// du terme.
pub(super) struct Hit<T> {
    pub(super) range: Range<usize>,
    pub(super) tag: T,
}

/// Les lectures de `terms` dans `text`, de gauche à droite.
pub(super) fn scan<T: Copy>(text: &str, terms: &[Term<'_, T>]) -> Vec<Hit<T>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut hits = Vec::new();
    let mut at = 0;
    while let Some(&(start, _)) = chars.get(at) {
        let Some((len, tag)) = longest_at(&chars, at, terms) else {
            at += 1;
            continue;
        };
        let end = chars
            .get(at + len)
            .map_or(text.len(), |&(offset, _)| offset);
        hits.push(Hit {
            range: start..end,
            tag,
        });
        at += len;
    }
    hits
}

/// Le terme le plus long qui se lit à `chars[at]` entre frontières de mots
/// — sa longueur en caractères et son étiquette — le premier à longueur
/// égale.
fn longest_at<T: Copy>(
    chars: &[(usize, char)],
    at: usize,
    terms: &[Term<'_, T>],
) -> Option<(usize, T)> {
    if !breaks_word(chars, at.checked_sub(1)) {
        return None;
    }
    let mut best: Option<(usize, T)> = None;
    for term in terms {
        let Some(len) = matched_len(chars, at, term.text) else {
            continue;
        };
        if breaks_word(chars, Some(at + len)) && best.is_none_or(|(longest, _)| len > longest) {
            best = Some((len, term.tag));
        }
    }
    best
}

/// Le caractère de rang `index` n'est ni lettre ni chiffre, ou il n'y en a
/// pas : un mot s'arrête là.
fn breaks_word(chars: &[(usize, char)], index: Option<usize>) -> bool {
    index
        .and_then(|index| chars.get(index))
        .is_none_or(|&(_, letter)| !letter.is_alphanumeric())
}

/// Nombre de caractères que `term` lit depuis `chars[at]`, lettre à lettre
/// sans égard à la casse ; `None` s'il ne s'y lit pas entier. Un terme vide
/// ne se lit nulle part : la lecture n'avancerait pas.
fn matched_len(chars: &[(usize, char)], at: usize, term: &str) -> Option<usize> {
    let mut len = 0;
    for expected in term.chars() {
        let &(_, found) = chars.get(at + len)?;
        if !same_letter(found, expected) {
            return None;
        }
        len += 1;
    }
    (len > 0).then_some(len)
}

/// `a` et `b` sont une même lettre à la casse près : `s` et `S`, `š` et
/// `Š`, `њ` et `Њ`.
fn same_letter(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les lectures de `terms`, étiquetés par leur rang, comme
    /// `(plage, rang)`.
    fn hits(text: &str, terms: &[&str]) -> Vec<(Range<usize>, usize)> {
        let terms: Vec<Term<'_, usize>> = terms
            .iter()
            .enumerate()
            .map(|(tag, text)| Term { text, tag })
            .collect();
        scan(text, &terms)
            .into_iter()
            .map(|hit| (hit.range, hit.tag))
            .collect()
    }

    #[test]
    fn scan_reads_a_term_between_word_boundaries_only() {
        let text = "Svarog, Svarogov, svarog2 et (svarog).";
        assert_eq!(hits(text, &["Svarog"]), [(0..6, 0), (30..36, 0)]);
        assert_eq!(&text[30..36], "svarog", "la plage se découpe dans le texte");
        assert_eq!(
            hits("Svarog", &["Svarog"]),
            [(0..6, 0)],
            "seul, aux deux bords"
        );
        assert!(hits("Svarogov", &["Svarog"]).is_empty());
    }

    #[test]
    fn scan_ignores_the_case_letter_by_letter_in_both_scripts() {
        assert_eq!(
            hits("NJEGOŠ et njegoš", &["Njegoš"]),
            [(0..7, 0), (11..18, 0)]
        );
        assert_eq!(hits("ЊЕГОШ и његош", &["Његош"]), [(0..10, 0), (14..24, 0)]);
        assert!(
            hits("Njegos", &["Njegoš"]).is_empty(),
            "un diacritique compte"
        );
    }

    #[test]
    fn scan_reads_a_term_of_several_words() {
        let text = "avec Claude Code, pas Claude.";
        assert_eq!(hits(text, &["Claude Code"]), [(5..16, 0)]);
    }

    #[test]
    fn scan_takes_the_longest_term_at_a_position_and_never_overlaps() {
        let text = "Svarog Engine et Svarog";
        assert_eq!(
            hits(text, &["Svarog", "Svarog Engine", "Engine"]),
            [(0..13, 1), (17..23, 0)],
            "« Engine » est déjà lu dans « Svarog Engine »"
        );
    }

    #[test]
    fn scan_prefers_the_first_term_at_equal_length() {
        assert_eq!(hits("Svarog", &["svarog", "SVAROG"]), [(0..6, 0)]);
    }

    #[test]
    fn scan_never_reads_an_empty_term() {
        assert!(hits("Svarog", &[""]).is_empty());
    }
}
