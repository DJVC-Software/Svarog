//! Catalogue de voix : ce qu'un moteur de synthèse propose, chaque voix
//! désignée par un identifiant opaque.
//!
//! L'appelant choisit une voix par son [`VoiceId`] et ne lit du reste que
//! de quoi choisir : un nom, une langue BCP 47, un genre si le moteur
//! l'étiquette, et le [`Provider`] qui la sert — parce qu'un identifiant
//! n'a de sens que chez le fournisseur qui l'a émis. Le catalogue est ce
//! que [`Synthesizer::voices`](crate::Synthesizer::voices) rend ;
//! l'adaptateur le remplit depuis son moteur, le domaine ne fait que le
//! porter.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::language::LanguageTag;

/// Identifiant d'une voix, tel que le fournisseur l'émet.
///
/// Opaque : le domaine ne le lit pas, il le rend au fournisseur qui l'a
/// émis. Sérialisé comme la chaîne qu'il enveloppe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VoiceId(String);

impl VoiceId {
    /// Enveloppe `id` tel quel.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// L'identifiant, tel que le fournisseur l'émet.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VoiceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Genre d'une voix, quand le fournisseur l'étiquette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Gender {
    /// Voix féminine.
    Female,
    /// Voix masculine.
    Male,
    /// Ni l'un ni l'autre, d'après le fournisseur.
    Neutral,
}

/// Fournisseur qui émet et sert une voix.
///
/// Ouvert : `Other` accueille un moteur que le dépôt ne connaît pas sans
/// que le catalogue change de forme. Sérialisé par son nom, `"Piper"`, et
/// `{"Other":"…"}` pour le dernier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Provider {
    /// `ElevenLabs`, service distant (SV-100).
    ElevenLabs,
    /// Google Cloud Text-to-Speech, service distant (SV-101).
    GoogleTts,
    /// Piper, local (SV-099).
    Piper,
    /// Un moteur que le dépôt ne connaît pas, sous le nom qu'il se donne.
    Other(String),
}

/// Une voix du catalogue.
///
/// Les champs sont publics : aucune règle ne les lie, l'adaptateur les
/// remplit depuis son moteur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Voice {
    /// Identifiant sous lequel une [`SynthRequest`](crate::SynthRequest)
    /// désigne cette voix.
    pub id: VoiceId,
    /// Nom lisible, tel que le fournisseur l'affiche.
    pub name: String,
    /// Langue parlée, avec écriture et région quand le fournisseur les dit.
    pub language: LanguageTag,
    /// Genre, quand le fournisseur l'étiquette.
    pub gender: Option<Gender>,
    /// Qui sert cette voix : l'identifiant n'a de sens que chez lui.
    pub provider: Provider,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn serbian() -> Result<Voice, Box<dyn StdError>> {
        Ok(Voice {
            id: VoiceId::new("sr_RS-serbski_institut-medium"),
            name: "Serbski institut".to_owned(),
            language: LanguageTag::parse("sr-RS")?,
            gender: None,
            provider: Provider::Piper,
        })
    }

    #[test]
    fn voice_id_is_kept_verbatim_and_written_as_is() -> TestResult {
        let id = VoiceId::new("21m00Tcm4TlvDq8ikWAM");
        assert_eq!(id.as_str(), "21m00Tcm4TlvDq8ikWAM");
        assert_eq!(id.to_string(), "21m00Tcm4TlvDq8ikWAM");
        assert_eq!(serde_json::to_string(&id)?, "\"21m00Tcm4TlvDq8ikWAM\"");
        assert_eq!(
            serde_json::from_str::<VoiceId>("\"21m00Tcm4TlvDq8ikWAM\"")?,
            id
        );
        Ok(())
    }

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let voice = serbian()?;
        let json = serde_json::to_string(&voice)?;
        assert_eq!(
            json,
            concat!(
                r#"{"id":"sr_RS-serbski_institut-medium","name":"Serbski institut","#,
                r#""language":"sr-RS","gender":null,"provider":"Piper"}"#
            )
        );
        assert_eq!(serde_json::from_str::<Voice>(&json)?, voice);
        let labelled = Voice {
            gender: Some(Gender::Female),
            provider: Provider::ElevenLabs,
            ..voice
        };
        let json = serde_json::to_string(&labelled)?;
        assert!(
            json.ends_with(r#""gender":"Female","provider":"ElevenLabs"}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<Voice>(&json)?, labelled);
        Ok(())
    }

    #[test]
    fn every_provider_round_trips_and_an_unknown_one_keeps_its_name() -> TestResult {
        for provider in [
            Provider::ElevenLabs,
            Provider::GoogleTts,
            Provider::Piper,
            Provider::Other("azure".to_owned()),
        ] {
            let json = serde_json::to_string(&provider)?;
            assert_eq!(serde_json::from_str::<Provider>(&json)?, provider, "{json}");
        }
        assert_eq!(
            serde_json::to_string(&Provider::GoogleTts)?,
            "\"GoogleTts\""
        );
        assert_eq!(
            serde_json::to_string(&Provider::Other("azure".to_owned()))?,
            r#"{"Other":"azure"}"#
        );
        Ok(())
    }

    #[test]
    fn json_refuses_an_invalid_language_and_an_unknown_field() {
        let refused =
            |json: &str| serde_json::from_str::<Voice>(json).map_err(|error| error.to_string());
        assert!(
            refused(concat!(
                r#"{"id":"v","name":"V","language":"xx-YY-zz","gender":null,"#,
                r#""provider":"Piper"}"#
            ))
            .is_err_and(|message| {
                message.starts_with("« xx-YY-zz » n'est pas une étiquette de langue")
            }),
            "la règle de l'étiquette vaut pour un catalogue lu d'un fichier"
        );
        assert!(
            refused(concat!(
                r#"{"id":"v","name":"V","language":"fr","gender":null,"provider":"Piper","#,
                r#""preview_url":"https://example.invalid/v.mp3"}"#
            ))
            .is_err_and(|message| message.starts_with("unknown field `preview_url`")),
            "ce que le fournisseur ajoute reste chez l'adaptateur"
        );
    }
}
