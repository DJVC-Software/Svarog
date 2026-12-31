//! Du latin vers le cyrillique : le digraphe d'abord, la lettre simple
//! ensuite. `lj`, `nj` et `dž` sont toujours lus comme une lettre : c'est
//! la règle simple, et sa limite. Là où deux lettres se suivent sans former
//! le digraphe — « injekcija », « nadživeti » — seul un dictionnaire
//! tranche ; les deux lettres y deviennent le digraphe (« ињекција » pour
//! « инјекција ») et le lecteur le sait. Un digraphe prend la casse de sa
//! première lettre : `Lj` et `LJ` font `Љ`.

use super::table;

/// `text` en alphabet cyrillique ; ce qui n'est pas une lettre latine
/// serbe passe tel quel.
pub(super) fn from_latin(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut rest = chars.as_slice();
    while let Some(&first) = rest.first() {
        let Some((cyrillic, width)) = letter(rest) else {
            out.push(first);
            rest = &rest[1..];
            continue;
        };
        if first.is_uppercase() {
            out.extend(cyrillic.to_uppercase());
        } else {
            out.push(cyrillic);
        }
        rest = &rest[width..];
    }
    out
}

/// La lettre cyrillique en tête de `chars` et le nombre de caractères
/// latins qu'elle couvre : deux pour un digraphe, un sinon.
fn letter(chars: &[char]) -> Option<(char, usize)> {
    let digraph = chars.get(..2).and_then(table::cyrillic);
    digraph.map(|cyrillic| (cyrillic, 2)).or_else(|| {
        chars
            .get(..1)
            .and_then(table::cyrillic)
            .map(|cyrillic| (cyrillic, 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digraph_takes_the_case_of_its_first_letter() {
        assert_eq!(from_latin("Ljubljana"), "Љубљана");
        assert_eq!(from_latin("LJUBLJANA"), "ЉУБЉАНА");
        assert_eq!(from_latin("Njegoš"), "Његош");
        assert_eq!(from_latin("NJEGOŠ"), "ЊЕГОШ");
        assert_eq!(from_latin("Džak"), "Џак");
        assert_eq!(from_latin("DŽAK"), "ЏАК");
    }

    #[test]
    fn a_digraph_is_read_before_its_letters() {
        assert_eq!(from_latin("lj nj dž"), "љ њ џ");
        assert_eq!(from_latin("l j n j d ž"), "л ј н ј д ж");
    }

    #[test]
    fn two_letters_that_do_not_form_a_digraph_are_still_read_as_one() {
        // La limite documentée : « injekcija » s'écrit « инјекција ».
        assert_eq!(from_latin("injekcija"), "ињекција");
        assert_eq!(from_latin("nadživeti"), "наџивети");
    }

    #[test]
    fn the_whole_latin_alphabet_reads_in_order() {
        assert_eq!(
            from_latin("abvgdđežzijklljmnnjoprstćufhcčdžš"),
            "абвгдђежзијклљмнњопрстћуфхцчџш"
        );
        assert_eq!(
            from_latin("ABVGDĐEŽZIJKLLJMNNJOPRSTĆUFHCČDŽŠ"),
            "АБВГДЂЕЖЗИЈКЛЉМНЊОПРСТЋУФХЦЧЏШ"
        );
    }

    #[test]
    fn what_is_not_a_serbian_letter_passes_through() {
        assert_eq!(
            from_latin("Qq Ww Xx Yy — 42, é/ü!"),
            "Qq Ww Xx Yy — 42, é/ü!"
        );
        assert_eq!(
            from_latin("ǉ ǌ ǆ"),
            "ǉ ǌ ǆ",
            "les digraphes précomposés d'Unicode"
        );
        assert_eq!(from_latin(""), "");
    }
}
