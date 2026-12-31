//! `SubRip` : un numéro, `HH:MM:SS,mmm --> HH:MM:SS,mmm`, le texte, une ligne
//! vide ; et sa relecture (`read.rs`), pour rejouer un fichier corrigé à la
//! main.

use std::fmt;

use crate::error::Error;
use crate::language::LanguageTag;
use crate::transcript::Transcript;

use super::{Instant, cues};

mod read;

impl Transcript {
    /// Sous-titres `SubRip` : un numéro à partir de 1, `HH:MM:SS,mmm -->
    /// HH:MM:SS,mmm`, une ou deux lignes de texte, une ligne vide.
    ///
    /// Un segment devient un ou plusieurs sous-titres : son texte est replié
    /// à 42 caractères par ligne sur des frontières de mots, deux lignes par
    /// sous-titre au plus, sans couper un mot ; ses retours à la ligne sont
    /// gardés. Le temps du segment se partage entre ses sous-titres : chacun
    /// commence avec son premier mot quand chaque mot est horodaté, à parts
    /// égales sinon. Les bornes sont arrondies à la milliseconde la plus
    /// proche, la moitié vers le haut ; un instant négatif s'écrit à zéro.
    #[must_use]
    pub fn to_srt(&self) -> String {
        Srt(self).to_string()
    }

    /// Relit des sous-titres `SubRip` — ceux de [`Transcript::to_srt`],
    /// corrigés à la main : un segment par sous-titre, son texte avec ses
    /// retours à la ligne, sans horodatage au mot, avec la confiance `1`
    /// d'un texte relu. SRT ne dit pas la langue : c'est `language`.
    ///
    /// Les libertés d'un éditeur sont admises : fins de ligne Windows,
    /// marque d'ordre d'octets en tête, lignes vides en nombre quelconque
    /// entre deux sous-titres, heures sur un chiffre ou sur plus de deux.
    /// Le numéro d'un sous-titre est lu, pas vérifié.
    ///
    /// # Errors
    ///
    /// [`Error::SubtitleSyntax`] avec la première ligne fautive : numéro
    /// attendu, horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` attendu, fin qui
    /// ne suit pas le début, texte attendu.
    pub fn from_srt(language: LanguageTag, srt: &str) -> Result<Self, Error> {
        Ok(Self {
            language,
            segments: read::segments(srt)?,
        })
    }
}

/// La transcription, écrite en SRT par `Display`.
struct Srt<'a>(&'a Transcript);

impl fmt::Display for Srt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, cue) in cues(self.0).iter().enumerate() {
            writeln!(
                f,
                "{}\n{} --> {}\n{}\n",
                index + 1,
                timestamp(cue.start),
                timestamp(cue.end),
                cue.lines.join("\n")
            )?;
        }
        Ok(())
    }
}

/// `HH:MM:SS,mmm`, les heures sur deux chiffres au moins.
fn timestamp(at: Instant) -> String {
    let clock = at.clock(1_000);
    format!(
        "{:02}:{:02}:{:02},{:03}",
        clock.hours, clock.minutes, clock.seconds, clock.fraction
    )
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{Ratio, Timecode};

    use crate::subtitles::reference::reference;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_reference_srt_is_the_snapshot() -> TestResult {
        insta::assert_snapshot!("reference_srt", reference()?.to_srt());
        Ok(())
    }

    #[test]
    fn to_srt_after_from_srt_writes_the_same_file_again() -> TestResult {
        let written = reference()?.to_srt();
        let read = Transcript::from_srt(LanguageTag::parse("fr")?, &written)?;
        assert_eq!(read.to_srt(), written);
        assert_eq!(read.segments.len(), 8, "un segment par sous-titre");
        assert!(
            read.segments
                .iter()
                .all(|segment| segment.words().is_empty()),
            "SRT n'horodate pas les mots"
        );
        Ok(())
    }

    #[test]
    fn from_srt_reads_a_hand_corrected_file_as_written() -> TestResult {
        // Marque d'ordre d'octets, fins de ligne Windows, blancs autour du
        // numéro, trois lignes vides entre deux sous-titres, heures sur un
        // puis trois chiffres, pas de ligne vide finale.
        let corrected = concat!(
            "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nПрва линија,\r\nдруга линија.\r\n",
            "\r\n\r\n\r\n2\r\n100:00:00,000 --> 100:00:01,000\r\nUne heure plus tard."
        );
        let transcript = Transcript::from_srt(LanguageTag::parse("sr-Cyrl")?, corrected)?;
        assert_eq!(transcript.language.as_str(), "sr-Cyrl");
        let [first, second] = transcript.segments.as_slice() else {
            return Err(format!("{} segments", transcript.segments.len()).into());
        };
        assert_eq!(first.text(), "Прва линија,\nдруга линија.");
        assert_eq!(first.range().start(), Timecode::new(3, 2)?);
        assert_eq!(first.range().end(), Timecode::new(11, 4)?);
        assert_eq!(first.confidence().get(), Ratio::new(1, 1)?);
        assert_eq!(second.range().start(), Timecode::new(360_000, 1)?);
        assert_eq!(
            transcript.to_srt(),
            concat!(
                "1\n00:00:01,500 --> 00:00:02,750\nПрва линија,\nдруга линија.\n\n",
                "2\n100:00:00,000 --> 100:00:01,000\nUne heure plus tard.\n\n"
            ),
            "relu tel quel, réécrit au propre"
        );
        Ok(())
    }

    #[test]
    fn from_srt_names_the_first_faulty_line_with_the_domain_message() -> TestResult {
        let refused = Transcript::from_srt(LanguageTag::parse("fr")?, "\n\nun\n");
        assert_eq!(
            refused,
            Err(Error::SubtitleSyntax {
                line: 3,
                reason: "numéro de sous-titre attendu".to_owned(),
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("sous-titres, ligne 3 : numéro de sous-titre attendu".to_owned())
        );
        Ok(())
    }
}
