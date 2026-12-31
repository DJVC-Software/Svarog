//! Les paramètres des deux outils du domaine `speech` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer est déclaré `string` et jugé ici,
//! par les règles du domaine et par elles seules :
//!
//! - le texte et la voix forment une [`SynthRequest`], dont le constructeur
//!   refuse un texte vide (`empty_text`) ou de plus de 5 000 caractères
//!   (`speech_text_too_long`) — la règle que la désérialisation du domaine
//!   emprunte aussi ;
//! - une vitesse est la fraction « num/den » qu'un `Ratio` relit, et pas
//!   nulle : ce qui ne l'est pas est refusé par `invalid_speed`. Ce qu'un
//!   moteur admet autour de 1 est à lui, et il le refuse lui-même ;
//! - une langue est l'étiquette BCP 47 que [`LanguageTag::parse`] lit,
//!   refusée sinon par `invalid_language_tag`.
//!
//! L'identifiant d'une voix n'est pas jugé : il est opaque, et le moteur
//! qui l'a émis est le seul à savoir s'il existe — son refus dit la
//! réponse. Il n'entre dans aucun nom de fichier d'ici : le nom rangé est
//! une empreinte (`shelf.rs`).

use std::num::{NonZeroU8, NonZeroU32};

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_speech::{AudioFormat, AudioSpec, LanguageTag, SynthRequest, VoiceId};
use svarog_timeline::Ratio;

use crate::error::adapter::INVALID_SPEED;
use crate::error::{ToolError, tool_error};

/// La vitesse propre de la voix, sous la forme que le schéma publie.
const DEFAULT_SPEED: &str = "1/1";

/// La fréquence demandée au moteur : celle des timelines du projet et du
/// pipeline (SV-061).
const SAMPLE_RATE: NonZeroU32 = match NonZeroU32::new(48_000) {
    Some(rate) => rate,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Ce que le schéma publie sous `default`, et ce que `serde` met quand
/// `speed` est absent.
#[expect(
    clippy::unnecessary_wraps,
    reason = "serde exige le type du champ, et schemars publie ce qu'elle rend"
)]
fn default_speed() -> Option<String> {
    Some(DEFAULT_SPEED.to_owned())
}

/// Paramètres de `speech_synthesize`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SynthesizeParams {
    /// Texte à dire, tel qu'il sera prononcé : 5 000 caractères au plus.
    pub(super) text: String,
    /// Identifiant de la voix, recopié de l'`id` d'une voix de
    /// `speech_voices`.
    pub(super) voice_id: String,
    /// Vitesse relative à celle de la voix, en fraction « num/den » :
    /// « 11/10 » parle un dixième plus vite ; « 1/1 » par défaut.
    #[serde(default = "default_speed")]
    pub(super) speed: Option<String>,
}

/// Paramètres de `speech_voices`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct VoicesParams {
    /// Étiquette de langue BCP 47 — langue, puis écriture et région
    /// facultatives : « sr », « sr-Latn », « sr-Latn-RS ».
    pub(super) language: String,
}

impl SynthesizeParams {
    /// La requête que le moteur recevra, jugée.
    ///
    /// La forme demandée est du WAV 48 kHz mono, la forme de référence du
    /// pipeline : un moteur qui ne la sait pas rend la sienne — du MP3 pour
    /// `ElevenLabs` —, et le fichier rangé porte l'extension de ce qu'il a
    /// rendu.
    ///
    /// # Errors
    ///
    /// `invalid_speed` ; `empty_text` et `speech_text_too_long`, de la
    /// table du domaine.
    pub(super) fn request(self) -> Result<SynthRequest, ToolError> {
        let speed = speed(self.speed.as_deref().unwrap_or(DEFAULT_SPEED))?;
        let spec = AudioSpec {
            sample_rate: SAMPLE_RATE,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Wav,
        };
        Ok(SynthRequest::new(
            self.text,
            VoiceId::new(self.voice_id),
            speed,
            spec,
        )?)
    }
}

impl VoicesParams {
    /// La langue demandée, dans sa graphie conventionnelle.
    ///
    /// # Errors
    ///
    /// `invalid_language_tag`, de la table du domaine.
    pub(super) fn language(&self) -> Result<LanguageTag, ToolError> {
        Ok(LanguageTag::parse(&self.language)?)
    }
}

/// La vitesse qu'écrit `text`, lue par la grammaire du domaine : celle
/// qu'un `Ratio` sérialise et relit, sans second analyseur à la frontière.
fn speed(text: &str) -> Result<Ratio, ToolError> {
    let refused = |reason: String| {
        tool_error(INVALID_SPEED, format!("speed « {text} » : {reason}"))
            .with_details(json!({ "parameter": "speed" }))
    };
    let ratio: Ratio = serde_json::from_value(Value::String(text.to_owned()))
        .map_err(|refusal| refused(refusal.to_string()))?;
    // Le domaine admet zéro — c'est le bord de l'image pour une
    // proportion —, mais une voix à vitesse nulle ne dit rien.
    if ratio.num() == 0 {
        return Err(refused("vitesse nulle".to_owned()));
    }
    Ok(ratio)
}
