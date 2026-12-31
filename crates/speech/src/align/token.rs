//! Les mots du texte attendu, et la clé sous laquelle chaque mot se compare.
//!
//! Deux écritures d'un même mot doivent avoir la même clé : la casse ne
//! compte pas, ni la ponctuation qui le borde, ni l'apostrophe — `’`
//! typographique et `'` droite s'effacent toutes deux, « l’homme » et
//! « L'homme, » ont la clé `lhomme`. Les diacritiques comptent : « à » n'est
//! pas « a », comme dans le glossaire. En serbe, le cyrillique passe en
//! latin avant la comparaison : « Његош » et « Njegoš » ont la même clé, et
//! un moteur qui répond dans l'autre alphabet que le texte ne décale rien.
//!
//! Un mot du texte est ce que les blancs séparent. Un morceau qui n'a pas
//! de clé — « ! » ou « » » isolés par l'espace fine du français, un tiret
//! d'incise — ne se dit pas : il se colle au mot qui le précède, ou, en
//! tête, à celui qui le suit, avec les blancs du texte entre eux. Le texte
//! d'un mot rendu est donc une tranche du texte attendu, telle quelle.

use std::ops::Range;

use crate::serbian::{Script, transliterate};

/// Un mot du texte attendu : sa tranche du texte, et sa clé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) text: String,
    pub(super) key: String,
}

/// La clé de `word` : ses lettres et chiffres en minuscules, passés en
/// latin d'abord quand `serbian`.
pub(super) fn key(word: &str, serbian: bool) -> String {
    let latin = if serbian {
        transliterate(word, Script::Latin)
    } else {
        word.to_owned()
    };
    latin
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Les mots de `text`, dans l'ordre, chacun avec sa ponctuation isolée.
pub(super) fn expected(text: &str, serbian: bool) -> Vec<Token> {
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut pending: Option<usize> = None;
    for piece in pieces(text) {
        if key(&text[piece.clone()], serbian).is_empty() {
            match words.last_mut() {
                Some(last) => last.end = piece.end,
                None => pending = pending.or(Some(piece.start)),
            }
        } else {
            words.push(pending.take().unwrap_or(piece.start)..piece.end);
        }
    }
    words
        .into_iter()
        .map(|range| Token {
            key: key(&text[range.clone()], serbian),
            text: text[range].to_owned(),
        })
        .collect()
}

/// Les plages d'octets de ce que les blancs séparent dans `text`.
fn pieces(text: &str) -> Vec<Range<usize>> {
    let mut pieces = Vec::new();
    let mut start = None;
    for (at, letter) in text.char_indices() {
        match (letter.is_whitespace(), start) {
            (true, Some(from)) => {
                pieces.push(from..at);
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    if let Some(from) = start {
        pieces.push(from..text.len());
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(tokens: &[Token]) -> Vec<&str> {
        tokens.iter().map(|token| token.text.as_str()).collect()
    }

    #[test]
    fn key_ignores_case_and_the_punctuation_around_a_word() {
        assert_eq!(key("Bonjour,", false), "bonjour");
        assert_eq!(key("«BONJOUR»", false), "bonjour");
        assert_eq!(key(" bonjour.", false), "bonjour");
    }

    #[test]
    fn key_erases_both_french_apostrophes() {
        assert_eq!(key("l’homme", false), "lhomme");
        assert_eq!(key("L'homme", false), "lhomme");
    }

    #[test]
    fn key_keeps_diacritics_and_digits() {
        assert_eq!(key("À", false), "à");
        assert_ne!(key("à", false), key("a", false));
        assert_eq!(key("2024.", false), "2024");
    }

    #[test]
    fn key_reads_serbian_cyrillic_as_latin_only_in_serbian() {
        assert_eq!(key("Његош", true), "njegoš");
        assert_eq!(key("NJEGOŠ", true), "njegoš");
        assert_eq!(
            key("Његош", false),
            "његош",
            "hors du serbe, rien ne change"
        );
    }

    #[test]
    fn expected_splits_on_every_blank() {
        let tokens = expected(" Le\tchat\n dort ", false);
        assert_eq!(texts(&tokens), ["Le", "chat", "dort"]);
        assert_eq!(tokens[1].key, "chat");
    }

    #[test]
    fn expected_glues_isolated_punctuation_to_the_previous_word_with_its_spacing() {
        // U+00A0 : l'espace insécable que le français met avant « ! ».
        let tokens = expected("Bonjour\u{a0}! Ça va ? — oui", false);
        assert_eq!(texts(&tokens), ["Bonjour\u{a0}!", "Ça", "va ? —", "oui"]);
        assert_eq!(tokens[0].key, "bonjour");
        assert_eq!(tokens[2].key, "va");
    }

    #[test]
    fn expected_glues_leading_punctuation_to_the_first_word() {
        let tokens = expected("« Svarog »", false);
        assert_eq!(texts(&tokens), ["« Svarog »"]);
        assert_eq!(tokens[0].key, "svarog");
    }

    #[test]
    fn expected_has_no_word_in_a_text_without_letters() {
        assert!(expected("— ! ?", false).is_empty());
        assert!(expected("", false).is_empty());
    }
}
