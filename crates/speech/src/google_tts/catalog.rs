//! Le catalogue de voix du service, `GET /v1/voices?languageCode=…`,
//! traduit en [`Voice`].
//!
//! Le service décrit une voix par `name` — `sr-RS-Standard-A`, à la fois
//! identifiant et nom lisible —, ses `languageCodes` BCP 47 et son
//! `ssmlGender`. Le paramètre `languageCode` lui fait filtrer par préfixe ;
//! la règle du port ([`Synthesizer::voices`]) est plus stricte — `sr-Cyrl`
//! ne rend pas une voix `sr-RS` — et se vérifie ici sur chaque étiquette
//! ([`LanguageTag::refines`]). Une voix est rendue une fois, sous la
//! première étiquette qui convient ; ce que le service ne dit pas dans une
//! forme lisible est ignoré, pas deviné.
//!
//! [`Synthesizer::voices`]: crate::Synthesizer::voices

use serde::Deserialize;

use crate::error::Error;
use crate::http::Transport;
use crate::language::LanguageTag;
use crate::voice::{Gender, Provider, Voice, VoiceId};

/// Les voix du service dont une langue est `lang` ou la raffine.
///
/// # Errors
///
/// Celles du transport ; [`Error::UnexpectedResponse`] si le corps n'est
/// pas le catalogue documenté.
pub(super) fn voices(transport: &Transport, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
    let reply = transport.get(&["v1", "voices"], &[("languageCode", lang.as_str())])?;
    let listing: Listing =
        serde_json::from_slice(&reply.body).map_err(|source| Error::UnexpectedResponse {
            provider: Provider::GoogleTts,
            detail: format!("catalogue illisible : {source}"),
        })?;
    let voices: Vec<Voice> = listing
        .voices
        .into_iter()
        .filter_map(|entry| entry.into_voice(lang))
        .collect();
    tracing::debug!(lang = %lang, count = voices.len(), "catalogue Google TTS lu");
    Ok(voices)
}

/// Le corps de `GET /v1/voices`, dans ce qu'on en lit ; sans voix, le
/// service rend un objet vide.
#[derive(Deserialize)]
struct Listing {
    #[serde(default)]
    voices: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    #[serde(default)]
    language_codes: Vec<String>,
    ssml_gender: Option<String>,
}

impl Entry {
    fn into_voice(self, lang: &LanguageTag) -> Option<Voice> {
        let language = self
            .language_codes
            .iter()
            .filter_map(|code| LanguageTag::parse(code).ok())
            .find(|candidate| candidate.refines(lang))?;
        Some(Voice {
            id: VoiceId::new(&self.name),
            name: self.name,
            language,
            gender: self.ssml_gender.as_deref().and_then(gender),
            provider: Provider::GoogleTts,
        })
    }
}

/// Les valeurs de `SsmlVoiceGender` ; `SSML_VOICE_GENDER_UNSPECIFIED` et
/// tout le reste ne disent rien.
fn gender(label: &str) -> Option<Gender> {
    match label {
        "FEMALE" => Some(Gender::Female),
        "MALE" => Some(Gender::Male),
        "NEUTRAL" => Some(Gender::Neutral),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_voice_is_rendered_under_its_first_language_that_fits() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"languageCodes":["hr-HR","sr-RS"],"name":"sr-RS-Standard-A",
                "ssmlGender":"FEMALE","naturalSampleRateHertz":24000}"#,
        )?;
        assert_eq!(
            entry.into_voice(&LanguageTag::parse("sr")?),
            Some(Voice {
                id: VoiceId::new("sr-RS-Standard-A"),
                name: "sr-RS-Standard-A".to_owned(),
                language: LanguageTag::parse("sr-RS")?,
                gender: Some(Gender::Female),
                provider: Provider::GoogleTts,
            })
        );
        Ok(())
    }

    #[test]
    fn a_voice_without_a_matching_language_is_left_out() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"languageCodes":["sr-RS"],"name":"sr-RS-Standard-A","ssmlGender":"FEMALE"}"#,
        )?;
        assert!(entry.into_voice(&LanguageTag::parse("sr-Latn")?).is_none());
        let unreadable: Entry =
            serde_json::from_str(r#"{"languageCodes":["serbian"],"name":"x"}"#)?;
        assert!(unreadable.into_voice(&LanguageTag::parse("sr")?).is_none());
        Ok(())
    }

    #[test]
    fn an_unspecified_gender_is_none_and_an_empty_listing_reads() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"languageCodes":["sr-RS"],"name":"v","ssmlGender":"SSML_VOICE_GENDER_UNSPECIFIED"}"#,
        )?;
        assert_eq!(
            entry
                .into_voice(&LanguageTag::parse("sr")?)
                .map(|voice| voice.gender),
            Some(None)
        );
        let empty: Listing = serde_json::from_str("{}")?;
        assert!(empty.voices.is_empty());
        Ok(())
    }
}
