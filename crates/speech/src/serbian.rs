//! Le serbe s'écrit dans les deux alphabets ; sous-titres et synthèse
//! respectent celui qu'on demande.
//!
//! [`transliterate`] passe un texte d'une [`Script`] à l'autre selon la
//! table officielle (`table.rs`) : trente lettres, dont les trois digraphes
//! latins `lj`, `nj`, `dž` pour `љ`, `њ`, `џ`. Un digraphe capital s'écrit
//! `LJ` dans un mot en capitales et `Lj` sinon (`latin.rs`) ; en sens
//! inverse, `Lj` et `LJ` font `Љ` (`cyrillic.rs`). Ce qui n'est pas une
//! lettre serbe — chiffres, ponctuation, lettres d'une autre langue —
//! passe tel quel, dans les deux sens. Les lettres à diacritique sont
//! attendues précomposées (NFC) ; une base suivie d'un accent combinant
//! n'est pas une lettre de la table. Les digraphes précomposés d'Unicode —
//! `ǅ ǆ ǈ ǉ ǋ ǌ` et leurs capitales, U+01C4 à U+01CC — n'en sont pas non
//! plus : la table n'écrit un digraphe qu'en deux lettres, et ceux-là
//! passent tels quels.
//!
//! La limite : du latin vers le cyrillique, `nj` est toujours `њ`, même là
//! où le mot dit `n` puis `j` (« injekcija » → « ињекција », et non
//! « инјекција ») ; de même `lj` et `dž`. Seul un dictionnaire tranche, et
//! la règle reste simple : un texte serbe courant n'a presque jamais le cas.
//! Du cyrillique vers le latin, il n'y a pas d'ambiguïté.
//!
//! L'étiquette de langue pilote : [`Script::of`] lit `sr-Latn` et
//! `sr-Cyrl`, et rien d'autre — `sr`, `fr`, `ru-Cyrl` ne nomment aucune
//! écriture serbe. Avant l'export de sous-titres,
//! [`Transcript::in_script_of`] rend la transcription dans l'écriture que
//! l'étiquette visée nomme, inchangée si elle n'en nomme pas
//! (`transcript.rs`) ; avant la synthèse, [`SynthRequest::in_script_of`]
//! fait de même d'après l'étiquette de la voix : une voix qui n'en lit
//! qu'une le dit là, une voix `sr` ou `fr-FR` reçoit le texte tel quel
//! (`synth_request.rs`). Seul le serbe se translittère : une transcription
//! dans une autre langue est refusée ([`Error::NotSerbian`]) ; une requête
//! ne porte pas de langue, et son texte est cru serbe.
//!
//! [`Transcript::in_script_of`]: crate::Transcript::in_script_of
//! [`SynthRequest::in_script_of`]: crate::SynthRequest::in_script_of
//! [`Error::NotSerbian`]: crate::Error::NotSerbian

use crate::language::LanguageTag;

mod cyrillic;
mod latin;
mod synth_request;
mod table;
mod transcript;

/// La langue ISO 639 dont ces deux alphabets sont les écritures.
pub(crate) const SERBIAN: &str = "sr";

/// L'un des deux alphabets du serbe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    /// Latin serbe : `sr-Latn`, avec `č ć š ž đ` et les digraphes.
    Latin,
    /// Cyrillique serbe : `sr-Cyrl`, avec `ђ ј љ њ ћ џ`.
    Cyrillic,
}

impl Script {
    /// L'écriture serbe que `tag` nomme : [`Script::Latin`] pour `sr-Latn`,
    /// [`Script::Cyrillic`] pour `sr-Cyrl`, région ou non ; `None` pour une
    /// autre langue, sans sous-tag d'écriture, ou pour une autre écriture.
    #[must_use]
    pub fn of(tag: &LanguageTag) -> Option<Self> {
        if tag.language() != SERBIAN {
            return None;
        }
        match tag.script() {
            Some("Latn") => Some(Self::Latin),
            Some("Cyrl") => Some(Self::Cyrillic),
            _ => None,
        }
    }

    /// Le sous-tag ISO 15924 : `Latn`, `Cyrl`.
    const fn subtag(self) -> &'static str {
        match self {
            Self::Latin => "Latn",
            Self::Cyrillic => "Cyrl",
        }
    }
}

/// `text` dans l'écriture `to`, selon la table officielle du serbe. Ce qui
/// n'est pas une lettre serbe passe tel quel ; un texte déjà dans `to` est
/// rendu inchangé.
#[must_use]
pub fn transliterate(text: &str, to: Script) -> String {
    match to {
        Script::Latin => latin::from_cyrillic(text),
        Script::Cyrillic => cyrillic::from_latin(text),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use proptest::prelude::*;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_text_with_the_three_digraphs_round_trips() {
        let latin = "Ljiljana i Njegoš nose džak.";
        let cyrillic = "Љиљана и Његош носе џак.";
        assert_eq!(transliterate(latin, Script::Cyrillic), cyrillic);
        assert_eq!(transliterate(cyrillic, Script::Latin), latin);
        assert_eq!(
            transliterate(&transliterate(latin, Script::Cyrillic), Script::Latin),
            latin
        );
    }

    #[test]
    fn njegos_reads_the_same_in_both_scripts() {
        assert_eq!(transliterate("Njegoš", Script::Cyrillic), "Његош");
        assert_eq!(transliterate("Његош", Script::Latin), "Njegoš");
    }

    #[test]
    fn ljubljana_keeps_its_case_in_both_scripts() {
        assert_eq!(transliterate("Ljubljana", Script::Cyrillic), "Љубљана");
        assert_eq!(transliterate("Љубљана", Script::Latin), "Ljubljana");
        assert_eq!(transliterate("LJUBLJANA", Script::Cyrillic), "ЉУБЉАНА");
        assert_eq!(transliterate("ЉУБЉАНА", Script::Latin), "LJUBLJANA");
    }

    #[test]
    fn digits_punctuation_and_foreign_letters_pass_through() {
        let latin = "Ulica 12, Beograd — 3. maj 2024. (x, y, w, q) « 100 % »";
        let cyrillic = "Улица 12, Београд — 3. мај 2024. (x, y, w, q) « 100 % »";
        assert_eq!(transliterate(latin, Script::Cyrillic), cyrillic);
        assert_eq!(transliterate(cyrillic, Script::Latin), latin);
    }

    #[test]
    fn a_text_already_in_the_target_script_is_unchanged() {
        assert_eq!(transliterate("Njegoš", Script::Latin), "Njegoš");
        assert_eq!(transliterate("Његош", Script::Cyrillic), "Његош");
    }

    #[test]
    fn script_of_reads_a_serbian_script_subtag_and_nothing_else() -> TestResult {
        assert_eq!(Script::of(&"sr-Latn".parse()?), Some(Script::Latin));
        assert_eq!(Script::of(&"sr-Cyrl-RS".parse()?), Some(Script::Cyrillic));
        for tag in [
            "sr", "sr-RS", "sr-Grek", "zh-Hans", "ru-Cyrl", "en-Latn", "fr",
        ] {
            assert_eq!(Script::of(&tag.parse()?), None, "{tag}");
        }
        Ok(())
    }

    /// Les soixante lettres cyrilliques serbes, des blancs, des chiffres et
    /// de la ponctuation ; sans `л`+`ј`, `н`+`ј` ni `д`+`ж`, les trois
    /// paires que le latin ne distingue pas d'un digraphe.
    fn cyrillic_text() -> impl Strategy<Value = String> {
        let alphabet: Vec<char> = "абвгдђежзијклљмнњопрстћуфхцчџш"
            .chars()
            .flat_map(|letter| [letter].into_iter().chain(letter.to_uppercase()))
            .chain(" ,.!?-—:12345".chars())
            .collect();
        prop::collection::vec(prop::sample::select(alphabet), 0..48)
            .prop_map(String::from_iter)
            .prop_filter("paire ambiguë", |text| {
                let lowered: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
                !lowered
                    .windows(2)
                    .any(|pair| matches!(pair, ['л' | 'н', 'ј'] | ['д', 'ж']))
            })
    }

    proptest! {
        #[test]
        fn cyrillic_survives_a_round_trip_through_latin(text in cyrillic_text()) {
            let latin = transliterate(&text, Script::Latin);
            prop_assert_eq!(transliterate(&latin, Script::Cyrillic), text);
        }
    }
}
