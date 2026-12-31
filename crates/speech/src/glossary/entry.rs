//! Un terme du glossaire et les règles de ses textes.
//!
//! Chaque texte d'une entrée dit quelque chose : vide ou fait de blancs,
//! une `source` ne se reconnaît nulle part, une `target` ou une
//! `pronunciation` effacerait le terme ([`Error::BlankGlossaryField`]).
//! Et aucun n'est bordé de blancs ([`Error::PaddedGlossaryField`]) : un
//! fichier écrit à la main en laisse volontiers un, et « Svarog » ne se
//! lirait jamais dans « Svarog. », tandis qu'une prononciation « Svarogue »
//! avalerait l'espace qui suit — en silence dans les deux cas. Refuser
//! plutôt que rogner : un type construit est ce que le fichier dit.

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Un terme du glossaire.
///
/// Les champs sont publics ; les règles — des textes qui disent quelque
/// chose, sans blanc autour, un terme une seule fois — sont celles de
/// [`Glossary::new`](super::Glossary::new), qui possède les entrées.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GlossaryEntry {
    /// Le terme, tel qu'il s'écrit dans la langue source.
    pub source: String,
    /// Sa forme dans la langue cible ; `None` : la traduction le garde tel
    /// quel.
    pub target: Option<String>,
    /// Sa graphie pour le moteur de synthèse ; `None` : il se lit comme il
    /// s'écrit.
    pub pronunciation: Option<String>,
}

impl GlossaryEntry {
    /// Vérifie chaque texte présent, dans l'ordre du fichier ; `index` est
    /// le rang de l'entrée, à partir de 1, que l'erreur nomme.
    pub(super) fn check(&self, index: usize) -> Result<(), Error> {
        let fields = [
            ("source", Some(self.source.as_str())),
            ("target", self.target.as_deref()),
            ("pronunciation", self.pronunciation.as_deref()),
        ];
        for (field, text) in fields
            .into_iter()
            .filter_map(|(field, text)| Some((field, text?)))
        {
            if text.trim().is_empty() {
                return Err(Error::BlankGlossaryField { index, field });
            }
            if text.trim() != text {
                return Err(Error::PaddedGlossaryField { index, field });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::glossary::Glossary;
    use crate::glossary::tests::entry;

    use super::*;

    #[test]
    fn new_refuses_a_blank_text_by_its_entry_and_field() {
        let blank = |index, field| -> Result<Glossary, Error> {
            Err(Error::BlankGlossaryField { index, field })
        };
        for text in ["", " ", "\n\t"] {
            let entries = vec![entry("Svarog", None), entry(text, None)];
            assert_eq!(Glossary::new(entries), blank(2, "source"), "{text:?}");
            let entries = vec![entry("Svarog", Some(text))];
            assert_eq!(
                Glossary::new(entries),
                blank(1, "pronunciation"),
                "{text:?}"
            );
        }
        let mut targeted = entry("Svarog", None);
        targeted.target = Some(String::new());
        assert_eq!(
            Glossary::new(vec![targeted]).map_err(|error| error.to_string()),
            Err("entrée 1 du glossaire : `target` vide".to_owned())
        );
    }

    #[test]
    fn new_refuses_a_text_padded_with_blanks_by_its_entry_and_field() {
        let padded = |index, field| -> Result<Glossary, Error> {
            Err(Error::PaddedGlossaryField { index, field })
        };
        for text in ["Svarog ", " Svarog", "\tSvarog\n"] {
            let entries = vec![entry("ffmpeg", None), entry(text, None)];
            assert_eq!(Glossary::new(entries), padded(2, "source"), "{text:?}");
            let entries = vec![entry("Svarog", Some(text))];
            assert_eq!(
                Glossary::new(entries),
                padded(1, "pronunciation"),
                "{text:?}"
            );
        }
        let mut targeted = entry("Svarog", None);
        targeted.target = Some("Сварог ".to_owned());
        assert_eq!(
            Glossary::new(vec![targeted]).map_err(|error| error.to_string()),
            Err("entrée 1 du glossaire : `target` bordé de blancs".to_owned())
        );
        assert!(
            Glossary::new(vec![entry("Claude Code", Some("Clode Code"))]).is_ok(),
            "un blanc entre deux mots n'est pas un bord"
        );
    }
}
