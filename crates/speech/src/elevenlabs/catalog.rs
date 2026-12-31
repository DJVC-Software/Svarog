//! Le catalogue de voix du service, `GET /v1/voices`, traduit en [`Voice`].
//!
//! Le service décrit une voix par `voice_id`, `name`, des `labels` libres
//! (`gender`, `accent`, parfois `language`) et ses `verified_languages`,
//! chacune avec `language` ISO 639-1 et souvent `locale` (`en-US`). Une
//! voix vaut pour la langue demandée si l'une de ses langues — locale
//! d'abord, plus précise — est celle-là ou la raffine : c'est ce que le
//! port promet ([`Synthesizer::voices`]). Elle est rendue une fois, sous la
//! première étiquette qui convient ([`LanguageTag::refines`]) ; ce que le
//! service ne dit pas dans une forme lisible est ignoré, pas deviné.
//!
//! [`Synthesizer::voices`]: crate::Synthesizer::voices

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::error::Error;
use crate::http::Transport;
use crate::language::LanguageTag;
use crate::voice::{Gender, Provider, Voice, VoiceId};

/// Les voix du compte dont une langue est `lang` ou la raffine.
///
/// # Errors
///
/// Celles du transport ; [`Error::UnexpectedResponse`] si le corps n'est
/// pas le catalogue documenté.
pub(super) fn voices(transport: &Transport, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
    let reply = transport.get(&["v1", "voices"], &[])?;
    let listing: Listing =
        serde_json::from_slice(&reply.body).map_err(|source| Error::UnexpectedResponse {
            provider: Provider::ElevenLabs,
            detail: format!("catalogue illisible : {source}"),
        })?;
    let voices: Vec<Voice> = listing
        .voices
        .into_iter()
        .filter_map(|entry| entry.into_voice(lang))
        .collect();
    tracing::debug!(lang = %lang, count = voices.len(), "catalogue ElevenLabs lu");
    Ok(voices)
}

/// Le corps de `GET /v1/voices`, dans ce qu'on en lit ; le reste est
/// ignoré, le service en ajoute.
#[derive(Deserialize)]
struct Listing {
    voices: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    voice_id: String,
    name: Option<String>,
    #[serde(default)]
    labels: BTreeMap<String, Value>,
    #[serde(default)]
    verified_languages: Vec<VerifiedLanguage>,
    fine_tuning: Option<FineTuning>,
}

#[derive(Deserialize)]
struct VerifiedLanguage {
    language: Option<String>,
    locale: Option<String>,
}

#[derive(Deserialize)]
struct FineTuning {
    language: Option<String>,
}

impl Entry {
    fn into_voice(self, lang: &LanguageTag) -> Option<Voice> {
        let language = self.language_for(lang)?;
        Some(Voice {
            id: VoiceId::new(&self.voice_id),
            name: self.name.unwrap_or(self.voice_id),
            language,
            gender: self
                .labels
                .get("gender")
                .and_then(Value::as_str)
                .and_then(gender),
            provider: Provider::ElevenLabs,
        })
    }

    /// La première étiquette lisible qui est `lang` ou la raffine : les
    /// locales vérifiées, puis leurs langues, puis les étiquettes libres.
    fn language_for(&self, lang: &LanguageTag) -> Option<LanguageTag> {
        let verified = &self.verified_languages;
        let labelled = self.labels.get("language").and_then(Value::as_str);
        let tuned = self
            .fine_tuning
            .as_ref()
            .and_then(|tuning| tuning.language.as_deref());
        verified
            .iter()
            .filter_map(|entry| entry.locale.as_deref())
            .chain(
                verified
                    .iter()
                    .filter_map(|entry| entry.language.as_deref()),
            )
            .chain(labelled)
            .chain(tuned)
            .filter_map(|text| LanguageTag::parse(text).ok())
            .find(|candidate| candidate.refines(lang))
    }
}

/// Les valeurs que le service écrit dans `labels.gender`.
fn gender(label: &str) -> Option<Gender> {
    match label.trim().to_ascii_lowercase().as_str() {
        "female" => Some(Gender::Female),
        "male" => Some(Gender::Male),
        "neutral" => Some(Gender::Neutral),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_locale_wins_over_the_language_and_the_labels_come_last() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"voice_id":"v1","name":"Rachel",
                "labels":{"gender":"female","language":"sr","accent":"american"},
                "verified_languages":[{"language":"en","locale":"en-US"},{"language":"sr"}],
                "fine_tuning":{"language":"fr"}}"#,
        )?;
        let voice = entry.into_voice(&LanguageTag::parse("en")?);
        assert_eq!(
            voice.as_ref().map(|voice| voice.language.as_str()),
            Some("en-US")
        );
        assert_eq!(
            voice.as_ref().map(|voice| voice.gender),
            Some(Some(Gender::Female))
        );
        assert_eq!(voice.map(|voice| voice.name), Some("Rachel".to_owned()));
        Ok(())
    }

    #[test]
    fn a_voice_without_a_matching_language_is_left_out() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"voice_id":"v2","name":"Ana","labels":{"language":"english"},
                "verified_languages":[{"language":"hr","locale":"hr-HR"}]}"#,
        )?;
        assert!(entry.into_voice(&LanguageTag::parse("sr")?).is_none());
        Ok(())
    }

    #[test]
    fn a_nameless_voice_takes_its_id_and_an_odd_gender_is_none() -> TestResult {
        let entry: Entry = serde_json::from_str(
            r#"{"voice_id":"v3","labels":{"gender":"Robot"},"fine_tuning":{"language":"sr"}}"#,
        )?;
        let voice = entry.into_voice(&LanguageTag::parse("sr")?);
        assert_eq!(
            voice,
            Some(Voice {
                id: VoiceId::new("v3"),
                name: "v3".to_owned(),
                language: LanguageTag::parse("sr")?,
                gender: None,
                provider: Provider::ElevenLabs,
            })
        );
        Ok(())
    }
}
