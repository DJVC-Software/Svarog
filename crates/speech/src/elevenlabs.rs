//! Synthèse par le service `ElevenLabs` (SV-100) : la qualité de référence,
//! derrière le port [`Synthesizer`].
//!
//! Deux appels : `GET /v1/voices` pour le catalogue (`catalog.rs`), `POST
//! /v1/text-to-speech/{voice_id}` pour l'audio (`tts.rs`), sur l'hôte fixé
//! `https://api.elevenlabs.io`, par le fil commun des services distants
//! (`crate::http`) : la clé vient en [`SecretString`] et ne quitte jamais
//! l'en-tête `xi-api-key` — ni erreur ni journal ne la portent ; délai de
//! 60 s par requête ; réponse plafonnée à 50 Mio ; trois essais quand le
//! service limite le débit, l'attente lue dans `Retry-After`. Un refus
//! porte le message que le service écrit dans `detail` (`refusal.rs`).
//!
//! Le service rend du MP3 à 44,1 kHz, quel que soit l'`output_spec`
//! demandé : [`SynthOutput::spec`] le dit, et la durée est lue dans les
//! trames (`mp3.rs`). La conversion en WAV 48 kHz est l'affaire du crate
//! `media` (SV-061) ; le service de parole (SV-107) l'enchaînera. Le
//! modèle est `eleven_multilingual_v2` sauf réglage : d'après la
//! documentation du service, il couvre vingt-neuf langues, sans le serbe,
//! que `eleven_v3` couvre.
//!
//! Le port est synchrone et le client aussi : chaque appel passe par
//! [`off_the_runtime`], qui le déporte sur un fil dédié quand il vient
//! d'une tâche tokio.

use std::path::PathBuf;

use svarog_platform::secret::SecretString;

use crate::error::Error;
use crate::http::{Credential, Endpoint, Service, Transport, off_the_runtime};
use crate::language::LanguageTag;
use crate::synth::{SynthOutput, Synthesizer};
use crate::synth_request::SynthRequest;
use crate::voice::{Provider, Voice};

mod catalog;
mod mp3;
mod refusal;
#[cfg(test)]
mod tests;
mod tts;

/// Le modèle multilingue que le service applique sans `model_id`.
const DEFAULT_MODEL: &str = "eleven_multilingual_v2";

/// Le service, tel que le transport le connaît.
const SERVICE: Service = Service {
    provider: Provider::ElevenLabs,
    api_url: "https://api.elevenlabs.io",
    credential: Credential::Header("xi-api-key"),
    detail: refusal::detail,
};

/// Réglages de l'adaptateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevenLabsConfig {
    /// Dossier des MP3 rendus, créé s'il manque. Chaque fichier appartient
    /// à l'appelant une fois rendu.
    pub output_dir: PathBuf,
    /// `model_id` envoyé au service : `eleven_multilingual_v2` par défaut.
    pub model_id: String,
}

impl ElevenLabsConfig {
    /// Les réglages par défaut, avec `output_dir`.
    #[must_use]
    pub fn new(output_dir: PathBuf) -> Self {
        Self {
            output_dir,
            model_id: DEFAULT_MODEL.to_owned(),
        }
    }
}

/// Synthèse par le service `ElevenLabs`.
///
/// `Debug` masque la clé.
#[derive(Debug)]
pub struct ElevenLabsSynthesizer {
    transport: Transport,
    config: ElevenLabsConfig,
}

impl ElevenLabsSynthesizer {
    /// Le client vers `https://api.elevenlabs.io`, authentifié par
    /// `api_key`.
    ///
    /// # Errors
    ///
    /// [`Error::Unreachable`] si la pile TLS ne se construit pas.
    pub fn new(api_key: SecretString, config: ElevenLabsConfig) -> Result<Self, Error> {
        Self::with_endpoint(Endpoint::production(&SERVICE)?, api_key, config)
    }

    fn with_endpoint(
        endpoint: Endpoint,
        api_key: SecretString,
        config: ElevenLabsConfig,
    ) -> Result<Self, Error> {
        // Le client bloquant attend son fil d'exécuteur à la construction
        // comme il attend une réponse : hors de tout exécuteur aussi.
        let transport = off_the_runtime(|| Transport::new(SERVICE, endpoint, api_key))?;
        Ok(Self { transport, config })
    }
}

impl Synthesizer for ElevenLabsSynthesizer {
    /// Les voix du compte dont une langue vérifiée, ou étiquetée, est
    /// `lang` ou la raffine.
    ///
    /// # Errors
    ///
    /// [`Error::Unauthorized`], [`Error::RateLimited`], [`Error::Timeout`],
    /// [`Error::Unreachable`], [`Error::ServiceRefused`],
    /// [`Error::ResponseTooLarge`], [`Error::UnexpectedResponse`].
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
        off_the_runtime(|| catalog::voices(&self.transport, lang))
    }

    /// Un MP3 à 44,1 kHz sous `config.output_dir`, sa durée lue dans ses
    /// trames, son coût en caractères quand le service l'annonce.
    ///
    /// # Errors
    ///
    /// Celles de [`ElevenLabsSynthesizer::voices`], et
    /// [`Error::OutputUnwritable`] si le fichier ne s'écrit pas.
    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error> {
        off_the_runtime(|| tts::synthesize(&self.transport, &self.config, &req))
    }
}
