//! Où les termes sont dits dans une transcription, avant la traduction.
//!
//! La transcription n'est pas réécrite : elle reste ce que le moteur a
//! rendu, et une liste d'[`Occurrence`] dit où chaque terme est dit — le
//! segment, la plage d'octets dans son texte, l'entrée. C'est ce que
//! l'étape de traduction consomme : elle sait quoi protéger dans ce
//! qu'elle envoie et, au retour, quel terme chercher dans quel segment —
//! sa forme cible si l'entrée en a une, sa forme source sinon. Un balisage
//! dans le texte aurait fixé une convention que le traducteur, un agent
//! ou une API, ne connaît pas forcément, et altéré le texte que les
//! sous-titres et l'alignement lisent.
//!
//! Seule la forme source est cherchée : la transcription est dans la
//! langue source. Les mots horodatés ne sont pas marqués à part : c'est le
//! texte du segment que la traduction reçoit.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::transcript::Transcript;

use super::Glossary;
use super::scan::{Term, scan};

/// Un terme du glossaire, là où une transcription le dit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    /// Rang du segment dans [`Transcript::segments`].
    pub segment: usize,
    /// Plage d'octets du terme dans le texte du segment, telle que `str`
    /// se découpe : `&segment.text()[range]` est le terme, dans la casse
    /// où le moteur l'a écrit.
    pub range: Range<usize>,
    /// Rang de l'entrée dans [`Glossary::entries`].
    pub entry: usize,
}

impl Glossary {
    /// Où chaque terme est dit dans `transcript` : segment par segment, de
    /// gauche à droite, entre frontières de mots et sans égard à la casse ;
    /// à une position, l'entrée la plus longue, et jamais deux occurrences
    /// qui se chevauchent.
    #[must_use]
    pub fn apply_to_transcript(&self, transcript: &Transcript) -> Vec<Occurrence> {
        let terms: Vec<Term<'_, usize>> = self
            .entries
            .iter()
            .enumerate()
            .map(|(tag, term)| Term {
                text: &term.source,
                tag,
            })
            .collect();
        transcript
            .segments
            .iter()
            .enumerate()
            .flat_map(|(segment, said)| {
                scan(said.text(), &terms)
                    .into_iter()
                    .map(move |hit| Occurrence {
                        segment,
                        range: hit.range,
                        entry: hit.tag,
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, TimeRange, Timecode};

    use crate::confidence::Confidence;
    use crate::glossary::tests::entry;
    use crate::language::LanguageTag;
    use crate::segment::Segment;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Une transcription en français, un segment d'une seconde par texte,
    /// sans horodatage au mot.
    fn transcript(texts: &[&str]) -> Result<Transcript, Box<dyn StdError>> {
        let segments = texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let start = Timecode::new(i64::try_from(index)?, 1)?;
                let range = TimeRange::new(start, Timecode::new(1, 1)?)?;
                Ok(Segment::new(
                    range,
                    *text,
                    vec![],
                    Confidence::new(Ratio::new(1, 1)?)?,
                )?)
            })
            .collect::<Result<Vec<_>, Box<dyn StdError>>>()?;
        Ok(Transcript {
            language: LanguageTag::parse("fr")?,
            segments,
        })
    }

    #[test]
    fn svarog_is_marked_in_every_segment_where_it_is_said() -> TestResult {
        let glossary = Glossary::new(vec![entry("Svarog", None)])?;
        let transcript = transcript(&[
            "Svarog est un moteur.",
            "Rien ici.",
            "Avec SVAROG, on monte ; Svarogov non.",
        ])?;
        let occurrences = glossary.apply_to_transcript(&transcript);
        assert_eq!(
            occurrences,
            [
                Occurrence {
                    segment: 0,
                    range: 0..6,
                    entry: 0
                },
                Occurrence {
                    segment: 2,
                    range: 5..11,
                    entry: 0
                },
            ]
        );
        assert_eq!(
            &transcript.segments[2].text()[occurrences[1].range.clone()],
            "SVAROG"
        );
        Ok(())
    }

    #[test]
    fn an_occurrence_names_the_entry_it_reads() -> TestResult {
        let glossary = Glossary::new(vec![entry("ffmpeg", None), entry("Svarog", None)])?;
        let transcript = transcript(&["Svarog appelle ffmpeg."])?;
        let occurrences = glossary.apply_to_transcript(&transcript);
        let entries: Vec<&str> = occurrences
            .iter()
            .map(|occurrence| glossary.entries()[occurrence.entry].source.as_str())
            .collect();
        assert_eq!(entries, ["Svarog", "ffmpeg"], "dans l'ordre du texte");
        Ok(())
    }

    #[test]
    fn a_transcript_without_the_terms_has_no_occurrence() -> TestResult {
        let glossary = Glossary::new(vec![entry("Svarog", None)])?;
        assert!(
            glossary
                .apply_to_transcript(&transcript(&["Svarogov monte.", ""])?)
                .is_empty()
        );
        assert!(
            Glossary::new(vec![])?
                .apply_to_transcript(&transcript(&["Svarog"])?)
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn json_names_every_field_of_an_occurrence_and_round_trips() -> TestResult {
        let occurrence = Occurrence {
            segment: 2,
            range: 5..11,
            entry: 0,
        };
        let json = serde_json::to_string(&occurrence)?;
        assert_eq!(
            json,
            r#"{"segment":2,"range":{"start":5,"end":11},"entry":0}"#
        );
        assert_eq!(serde_json::from_str::<Occurrence>(&json)?, occurrence);
        Ok(())
    }
}
