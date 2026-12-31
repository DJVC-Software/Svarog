//! La translittération d'une transcription entière, avant l'export de
//! sous-titres.
//!
//! La transcription ne change pas de forme : les intervalles et les
//! confiances restent ; seuls les textes passent par [`transliterate`], et
//! l'étiquette de langue reçoit l'écriture visée. Seul le serbe a deux
//! alphabets : une transcription dans une autre langue est refusée plutôt
//! que passée lettre à lettre.

use crate::error::Error;
use crate::language::LanguageTag;
use crate::segment::{Segment, Word};
use crate::transcript::Transcript;

use super::{SERBIAN, Script, transliterate};

impl Transcript {
    /// La même transcription dans l'écriture que `tag` nomme — `sr-Latn`
    /// ou `sr-Cyrl`, région ou non ([`Script::of`]) — et inchangée quand
    /// `tag` n'en nomme aucune : `sr`, `sr-RS`, `fr`. C'est l'étiquette
    /// visée par l'export de sous-titres qui pilote.
    ///
    /// # Errors
    ///
    /// [`Error::NotSerbian`] quand `tag` nomme une écriture et que la
    /// transcription n'est pas en serbe.
    pub fn in_script_of(&self, tag: &LanguageTag) -> Result<Self, Error> {
        match Script::of(tag) {
            Some(script) => self.transliterated(script),
            None => Ok(self.clone()),
        }
    }

    /// La même transcription dans l'écriture `to` : le texte de chaque
    /// segment et de chaque mot passé par [`transliterate`], les intervalles
    /// et les confiances gardés, l'étiquette de langue avec l'écriture `to`
    /// — `sr` et `sr-Cyrl-RS` deviennent `sr-Latn` et `sr-Latn-RS`.
    ///
    /// # Errors
    ///
    /// [`Error::NotSerbian`] si la transcription n'est pas en serbe.
    pub fn transliterated(&self, to: Script) -> Result<Self, Error> {
        if self.language.language() != SERBIAN {
            return Err(Error::NotSerbian {
                language: self.language.to_string(),
            });
        }
        Ok(Self {
            language: with_script(&self.language, to),
            segments: self
                .segments
                .iter()
                .map(|segment| transliterate_segment(segment, to))
                .collect(),
        })
    }
}

/// `tag` avec l'écriture `to`, sa langue et sa région gardées.
fn with_script(tag: &LanguageTag, to: Script) -> LanguageTag {
    let mut text = format!("{}-{}", tag.language(), to.subtag());
    if let Some(region) = tag.region() {
        text.push('-');
        text.push_str(region);
    }
    match LanguageTag::parse(&text) {
        Ok(tag) => tag,
        // Langue et région viennent d'une étiquette validée, l'écriture de
        // la table : c'est `langue-écriture[-région]`, le sous-ensemble admis.
        Err(_) => unreachable!("une étiquette validée reste valide avec une autre écriture"),
    }
}

fn transliterate_segment(segment: &Segment, to: Script) -> Segment {
    let words = segment
        .words()
        .iter()
        .map(|word| Word {
            range: word.range,
            text: transliterate(&word.text, to),
            confidence: word.confidence,
        })
        .collect();
    let text = transliterate(segment.text(), to);
    match Segment::new(segment.range(), text, words, segment.confidence()) {
        Ok(segment) => segment,
        // Les intervalles sont ceux de `segment`, vérifiés à sa construction.
        Err(_) => unreachable!("un mot dans son segment y reste dans l'autre écriture"),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, TimeRange, Timecode};

    use crate::confidence::Confidence;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn certain() -> Result<Confidence, Box<dyn StdError>> {
        Ok(Confidence::new(Ratio::new(1, 1)?)?)
    }

    fn seconds(start: i64, duration: i64) -> Result<TimeRange, Box<dyn StdError>> {
        Ok(TimeRange::new(
            Timecode::new(start, 1)?,
            Timecode::new(duration, 1)?,
        )?)
    }

    fn word(text: &str, range: TimeRange) -> Result<Word, Box<dyn StdError>> {
        Ok(Word {
            range,
            text: text.to_owned(),
            confidence: certain()?,
        })
    }

    /// « Његош пише. » en `sr-Cyrl-RS`, un segment, deux mots horodatés.
    fn njegos_in_cyrillic() -> Result<Transcript, Box<dyn StdError>> {
        let words = vec![
            word("Његош", seconds(0, 1)?)?,
            word("пише.", seconds(1, 1)?)?,
        ];
        Ok(Transcript {
            language: LanguageTag::parse("sr-Cyrl-RS")?,
            segments: vec![Segment::new(
                seconds(0, 2)?,
                "Његош пише.",
                words,
                certain()?,
            )?],
        })
    }

    #[test]
    fn a_transliterated_transcript_changes_every_text_and_the_tag_only() -> TestResult {
        let cyrillic = njegos_in_cyrillic()?;
        let [segment] = cyrillic.segments.as_slice() else {
            return Err(format!("{} segments", cyrillic.segments.len()).into());
        };
        let latin = cyrillic.transliterated(Script::Latin)?;
        assert_eq!(latin.language.as_str(), "sr-Latn-RS");
        let [translit] = latin.segments.as_slice() else {
            return Err(format!("{} segments", latin.segments.len()).into());
        };
        assert_eq!(translit.text(), "Njegoš piše.");
        assert_eq!(translit.range(), segment.range());
        assert_eq!(translit.confidence(), segment.confidence());
        let texts: Vec<&str> = translit
            .words()
            .iter()
            .map(|word| word.text.as_str())
            .collect();
        assert_eq!(texts, ["Njegoš", "piše."]);
        assert_eq!(translit.words()[0].range, segment.words()[0].range);
        assert_eq!(latin.transliterated(Script::Cyrillic)?, cyrillic);
        Ok(())
    }

    #[test]
    fn a_transliterated_transcript_gives_a_script_to_a_tag_without_one() -> TestResult {
        let bare = Transcript {
            language: LanguageTag::parse("sr")?,
            segments: vec![],
        };
        assert_eq!(
            bare.transliterated(Script::Latin)?.language.as_str(),
            "sr-Latn"
        );
        assert_eq!(
            bare.transliterated(Script::Cyrillic)?.language.as_str(),
            "sr-Cyrl"
        );
        Ok(())
    }

    #[test]
    fn the_target_tag_drives_the_srt_into_its_script() -> TestResult {
        let cyrillic = njegos_in_cyrillic()?;
        let srt = cyrillic.in_script_of(&"sr-Latn".parse()?)?.to_srt();
        assert!(srt.contains("Njegoš piše."), "{srt}");
        assert!(!srt.contains("Његош"), "{srt}");
        let srt = cyrillic.in_script_of(&"sr-Cyrl-RS".parse()?)?.to_srt();
        assert!(srt.contains("Његош пише."), "{srt}");
        let latin = cyrillic.transliterated(Script::Latin)?;
        assert_eq!(latin.in_script_of(&"sr-Cyrl".parse()?)?, cyrillic);
        Ok(())
    }

    #[test]
    fn a_tag_without_a_serbian_script_leaves_the_transcript_unchanged() -> TestResult {
        let cyrillic = njegos_in_cyrillic()?;
        for tag in ["sr", "sr-RS", "fr", "ru-Cyrl", "en-Latn"] {
            assert_eq!(cyrillic.in_script_of(&tag.parse()?)?, cyrillic, "{tag}");
        }
        Ok(())
    }

    #[test]
    fn a_transcript_in_another_language_is_refused_a_serbian_script() -> TestResult {
        let french = Transcript {
            language: LanguageTag::parse("fr-FR")?,
            segments: vec![],
        };
        let refused = Err(Error::NotSerbian {
            language: "fr-FR".to_owned(),
        });
        assert_eq!(french.transliterated(Script::Cyrillic), refused);
        assert_eq!(french.in_script_of(&"sr-Cyrl".parse()?), refused);
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("« fr-FR » n'est pas du serbe : rien à translittérer".to_owned())
        );
        assert_eq!(french.in_script_of(&"fr-FR".parse()?)?, french);
        Ok(())
    }
}
