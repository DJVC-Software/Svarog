//! Des tokens de whisper aux mots.
//!
//! whisper ne rend pas de mots : il rend des tokens BPE, chacun avec son
//! texte en octets, son intervalle et sa probabilité. Un mot commence au
//! token dont le texte commence par une espace — la convention du
//! vocabulaire de whisper, hérité de GPT-2 — et court jusqu'au suivant :
//! ` Bon` + `jour` + `,` font `Bonjour,`. Trois pièges :
//!
//! - les tokens spéciaux (fin de texte, langue, horodatages `[_TT_150]`)
//!   sont dans la liste, entre les autres ; ils sont écartés sur leur
//!   identifiant, pas sur leur texte ;
//! - un caractère de plusieurs octets peut être coupé entre deux tokens :
//!   le texte d'un mot est assemblé en octets et décodé une fois entier ;
//! - une ponctuation précédée d'une espace, ` ?` ou ` !` à la française,
//!   n'est pas un mot : elle s'attache au mot qui la précède. Seuls les
//!   octets ASCII comptent pour en juger — un octet d'un caractère coupé
//!   ne s'y prend pas pour de la ponctuation.

use super::time::Span;

/// Un token de whisper, tel que le moteur le rend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    /// Texte en octets, pas forcément de l'UTF-8 à lui seul.
    pub(super) text: Vec<u8>,
    /// Fin de texte, langue, horodatage… : rien de ce qui a été dit.
    pub(super) special: bool,
    /// Intervalle que whisper lui donne.
    pub(super) span: Span,
    /// Probabilité, en millièmes (`assemble::per_mille`).
    pub(super) per_mille: u16,
}

/// Un mot assemblé : son texte, du début de son premier token à la fin de
/// son dernier, et la probabilité de son token le moins sûr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawWord {
    pub(super) text: String,
    pub(super) span: Span,
    pub(super) per_mille: u16,
}

/// Les tokens de ce qui a été dit : ni spéciaux, ni faits de blancs.
pub(super) fn spoken(tokens: &[Token]) -> impl Iterator<Item = &Token> {
    tokens
        .iter()
        .filter(|token| !token.special && !token.text.iter().all(u8::is_ascii_whitespace))
}

/// Les mots des tokens d'un segment, dans l'ordre.
pub(super) fn words(tokens: &[Token]) -> Vec<RawWord> {
    let mut words = Vec::new();
    let mut current: Option<Pending> = None;
    for token in spoken(tokens) {
        match current.as_mut() {
            Some(word) if !starts_a_word(&token.text) => word.push(token),
            _ => {
                let done = current.replace(Pending::start(token));
                words.extend(done.and_then(Pending::finish));
            }
        }
    }
    words.extend(current.and_then(Pending::finish));
    words
}

/// Une espace en tête, suivie d'autre chose que de la ponctuation ASCII.
fn starts_a_word(text: &[u8]) -> bool {
    match text.split_first() {
        Some((b' ', rest)) => rest
            .iter()
            .any(|byte| !byte.is_ascii_punctuation() && !byte.is_ascii_whitespace()),
        _ => false,
    }
}

/// Un mot en cours : ses octets, son intervalle, son token le moins sûr.
struct Pending {
    text: Vec<u8>,
    span: Span,
    per_mille: u16,
}

impl Pending {
    fn start(token: &Token) -> Self {
        Self {
            text: token.text.clone(),
            span: token.span,
            per_mille: token.per_mille,
        }
    }

    fn push(&mut self, token: &Token) {
        self.text.extend_from_slice(&token.text);
        self.span = self.span.to(token.span);
        self.per_mille = self.per_mille.min(token.per_mille);
    }

    /// Le mot, décodé ; `None` s'il ne reste rien une fois les blancs ôtés.
    fn finish(self) -> Option<RawWord> {
        let text = String::from_utf8_lossy(&self.text).trim().to_owned();
        (!text.is_empty()).then_some(RawWord {
            text,
            span: self.span,
            per_mille: self.per_mille,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(text: &[u8], t0: i64, t1: i64, per_mille: u16) -> Token {
        Token {
            text: text.to_vec(),
            special: false,
            span: Span::new(t0, t1),
            per_mille,
        }
    }

    fn special(text: &str, at: i64) -> Token {
        Token {
            special: true,
            ..token(text.as_bytes(), at, at, 1000)
        }
    }

    fn word(text: &str, t0: i64, t1: i64, per_mille: u16) -> RawWord {
        RawWord {
            text: text.to_owned(),
            span: Span::new(t0, t1),
            per_mille,
        }
    }

    #[test]
    fn tokens_after_a_leading_space_join_the_word_it_starts() {
        let tokens = [
            special("[_BEG_]", 0),
            token(b" Bon", 0, 20, 900),
            token(b"jour", 20, 45, 800),
            token(b",", 45, 50, 950),
            token(b" ceci", 60, 85, 990),
            token(b" est", 85, 100, 1000),
            special("[_TT_100]", 100),
            special("<|endoftext|>", 100),
        ];
        assert_eq!(
            words(&tokens),
            vec![
                word("Bonjour,", 0, 50, 800),
                word("ceci", 60, 85, 990),
                word("est", 85, 100, 1000),
            ]
        );
    }

    #[test]
    fn the_first_token_starts_a_word_without_a_leading_space() {
        let tokens = [token(b"Bonjour", 0, 40, 700), token(b" test", 40, 60, 600)];
        assert_eq!(
            words(&tokens),
            vec![word("Bonjour", 0, 40, 700), word("test", 40, 60, 600)]
        );
    }

    #[test]
    fn a_spaced_punctuation_mark_stays_with_the_word_before_it() {
        let tokens = [
            token(b" test", 0, 30, 900),
            token(b" ?", 30, 35, 400),
            token(b" Oui", 40, 60, 900),
            token(b" !", 60, 62, 500),
        ];
        assert_eq!(
            words(&tokens),
            vec![word("test ?", 0, 35, 400), word("Oui !", 40, 62, 500)]
        );
    }

    #[test]
    fn a_character_split_across_tokens_is_decoded_whole() {
        // « été » : `é` est C3 A9 en UTF-8, coupé entre les deux premiers
        // tokens, puis entier dans le troisième.
        let tokens = [
            token(b" \xC3", 0, 10, 900),
            token(b"\xA9t", 10, 20, 900),
            token(b"\xC3\xA9", 20, 30, 900),
        ];
        assert_eq!(words(&tokens), vec![word("été", 0, 30, 900)]);
    }

    #[test]
    fn a_leading_space_before_a_split_character_starts_a_word() {
        let tokens = [
            token(b" test", 0, 10, 900),
            token(b" \xC3", 10, 20, 900),
            token(b"\xA9t\xC3\xA9", 20, 30, 900),
        ];
        assert_eq!(
            words(&tokens),
            vec![word("test", 0, 10, 900), word("été", 10, 30, 900)]
        );
    }

    #[test]
    fn special_and_blank_tokens_are_neither_words_nor_time() {
        let tokens = [
            special("<|fr|>", 0),
            token(b" ", 0, 90, 100),
            token(b" oui", 90, 110, 950),
            token(b"  ", 110, 300, 10),
            special("<|endoftext|>", 300),
        ];
        assert_eq!(words(&tokens), vec![word("oui", 90, 110, 950)]);
        assert!(words(&[special("[_BEG_]", 0)]).is_empty());
        assert!(words(&[]).is_empty());
    }
}
