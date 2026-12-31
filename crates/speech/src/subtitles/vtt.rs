//! `WebVTT` : `WEBVTT`, une ligne vide, puis `HH:MM:SS.mmm --> HH:MM:SS.mmm`
//! et le texte de chaque sous-titre, sans identifiant.

use std::fmt;

use crate::transcript::Transcript;

use super::{Instant, cues};

impl Transcript {
    /// Sous-titres `WebVTT` : les mêmes que [`Transcript::to_srt`], sans
    /// numéro, avec un point avant les millisecondes.
    ///
    /// `&`, `<` et `>` s'écrivent `&amp;`, `&lt;` et `&gt;` : dans le texte
    /// d'un sous-titre VTT, `<` ouvre une balise.
    #[must_use]
    pub fn to_vtt(&self) -> String {
        Vtt(self).to_string()
    }
}

/// La transcription, écrite en VTT par `Display`.
struct Vtt<'a>(&'a Transcript);

impl fmt::Display for Vtt<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WEBVTT\n\n")?;
        for cue in cues(self.0) {
            writeln!(
                f,
                "{} --> {}\n{}\n",
                timestamp(cue.start),
                timestamp(cue.end),
                escape(&cue.lines.join("\n"))
            )?;
        }
        Ok(())
    }
}

/// `HH:MM:SS.mmm`, les heures sur deux chiffres au moins.
fn timestamp(at: Instant) -> String {
    let clock = at.clock(1_000);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        clock.hours, clock.minutes, clock.seconds, clock.fraction
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::subtitles::reference::reference;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_reference_vtt_is_the_snapshot() -> TestResult {
        insta::assert_snapshot!("reference_vtt", reference()?.to_vtt());
        Ok(())
    }

    #[test]
    fn to_vtt_escapes_the_markup_characters_and_keeps_the_rest() {
        assert_eq!(
            escape("Questions & réponses : <en direct> Његош"),
            "Questions &amp; réponses : &lt;en direct&gt; Његош"
        );
        assert_eq!(
            escape("&lt;"),
            "&amp;lt;",
            "un texte déjà échappé l'est deux fois"
        );
    }
}
