//! La translittération d'une requête, avant la synthèse.
//!
//! La requête ne change pas de forme : la voix, la vitesse et le format
//! restent ; seul le texte passe par [`transliterate`]. Une requête ne
//! porte pas de langue : c'est l'étiquette de la voix qui dit l'écriture,
//! et le texte est cru serbe.

use crate::error::Error;
use crate::language::LanguageTag;
use crate::synth_request::SynthRequest;

use super::{Script, transliterate};

impl SynthRequest {
    /// La même requête, son texte dans l'écriture que `tag` nomme —
    /// `sr-Latn` ou `sr-Cyrl`, région ou non ([`Script::of`]) — et inchangée
    /// quand `tag` n'en nomme aucune. C'est l'étiquette de la voix
    /// ([`Voice::language`](crate::Voice::language)) qui pilote : une voix
    /// qui ne lit qu'une écriture le dit là ; une voix `sr`, `sr-RS` ou
    /// `fr-FR` reçoit le texte tel quel.
    ///
    /// # Errors
    ///
    /// [`Error::TextTooLong`] quand la forme latine, plus longue de ses
    /// digraphes, dépasse la borne de [`SynthRequest::new`].
    pub fn in_script_of(&self, tag: &LanguageTag) -> Result<Self, Error> {
        match Script::of(tag) {
            Some(script) => self.transliterated(script),
            None => Ok(self.clone()),
        }
    }

    /// La même requête, son texte dans l'écriture `to`. Le texte est cru
    /// serbe : une requête ne porte pas de langue, rien n'est vérifié, et un
    /// texte d'une autre langue passerait lettre à lettre.
    ///
    /// # Errors
    ///
    /// [`Error::TextTooLong`] quand la forme latine, plus longue de ses
    /// digraphes, dépasse la borne de [`SynthRequest::new`].
    pub fn transliterated(&self, to: Script) -> Result<Self, Error> {
        Self::new(
            transliterate(self.text(), to),
            self.voice().clone(),
            self.speed(),
            self.output_spec(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};

    use svarog_timeline::Ratio;

    use crate::synth_request::{AudioFormat, AudioSpec};
    use crate::voice::{Provider, Voice, VoiceId};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn request(text: &str) -> Result<SynthRequest, Error> {
        let spec = AudioSpec {
            sample_rate: NonZeroU32::MIN,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Wav,
        };
        SynthRequest::new(text, VoiceId::new("v"), Ratio::default(), spec)
    }

    /// Une voix du catalogue dont seule l'étiquette compte ici.
    fn voice(language: &str) -> Result<Voice, Error> {
        Ok(Voice {
            id: VoiceId::new("v"),
            name: "V".to_owned(),
            language: LanguageTag::parse(language)?,
            gender: None,
            provider: Provider::Piper,
        })
    }

    #[test]
    fn a_voice_that_names_a_script_gets_its_text_in_that_script() -> TestResult {
        let cyrillic = request("Добар дан, Његош")?;
        let for_latin = cyrillic.in_script_of(&voice("sr-Latn")?.language)?;
        assert_eq!(for_latin.text(), "Dobar dan, Njegoš");
        assert_eq!(for_latin.voice(), cyrillic.voice());
        let for_cyrillic = for_latin.in_script_of(&voice("sr-Cyrl-RS")?.language)?;
        assert_eq!(for_cyrillic, cyrillic);
        Ok(())
    }

    #[test]
    fn a_voice_that_names_no_serbian_script_gets_the_text_as_is() -> TestResult {
        let cyrillic = request("Добар дан")?;
        for language in ["sr", "sr-RS", "fr-FR", "ru-Cyrl", "en-Latn"] {
            let tag = voice(language)?.language;
            assert_eq!(cyrillic.in_script_of(&tag)?, cyrillic, "{language}");
        }
        Ok(())
    }

    #[test]
    fn a_transliterated_request_keeps_everything_but_the_text() -> TestResult {
        let cyrillic = request("Добар дан")?;
        let latin = cyrillic.transliterated(Script::Latin)?;
        assert_eq!(latin.text(), "Dobar dan");
        assert_eq!(latin.voice(), cyrillic.voice());
        assert_eq!(latin.speed(), cyrillic.speed());
        assert_eq!(latin.output_spec(), cyrillic.output_spec());
        Ok(())
    }

    #[test]
    fn a_transliterated_request_refuses_a_latin_form_beyond_the_limit() -> TestResult {
        // 3 000 « љ » tiennent dans la requête ; en latin, 6 000 lettres.
        let refused = request(&"љ".repeat(3_000))?.transliterated(Script::Latin);
        assert_eq!(
            refused,
            Err(Error::TextTooLong {
                len: 6_000,
                max: 5_000
            })
        );
        Ok(())
    }
}
