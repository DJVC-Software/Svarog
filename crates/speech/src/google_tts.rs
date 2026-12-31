//! Synthèse par Google Cloud Text-to-Speech (SV-101) : l'alternative, avec
//! des voix `sr-RS` standard et `WaveNet`, derrière le port [`Synthesizer`].
//!
//! Deux appels : `GET /v1/voices?languageCode=…` pour le catalogue
//! (`catalog.rs`), `POST /v1/text:synthesize` pour l'audio (`tts.rs`), sur
//! l'hôte fixé `https://texttospeech.googleapis.com`, par le fil commun des
//! services distants (`crate::http`) : délai de 60 s par requête, réponse
//! plafonnée à 50 Mio, trois essais quand le service limite le débit,
//! l'attente lue dans `Retry-After`. Un refus porte le message que le
//! service écrit dans `error.message` (`refusal.rs`).
//!
//! La clé vient en [`SecretString`] et le service la lit dans le paramètre
//! d'URL `key` : l'URL entière est donc un secret. Le transport n'en
//! journalise que le chemin, retire la requête de ce que le réseau
//! rapporte, et expurge la clé de toute erreur qui la citerait — un
//! mandataire, une page d'erreur — avant qu'elle ne sorte d'ici. Les tests
//! le vérifient sur le journal comme sur les erreurs.
//!
//! Le service rend ce qu'on lui demande : `LINEAR16` à 48 kHz, mono, avec
//! son en-tête WAV, en base64 dans le JSON de réponse. Le fichier écrit est
//! ce WAV, sa forme et sa durée lues dans son en-tête (`wav.rs`) ;
//! [`SynthOutput::spec`] dit ce qu'on a eu. Le coût est compté ici, en
//! caractères du texte soumis : le service facture au caractère et ne
//! l'annonce dans aucun en-tête — c'est un calcul local, pas une lecture.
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
mod refusal;
#[cfg(test)]
mod tests;
mod tts;
mod wav;

/// Le service, tel que le transport le connaît.
const SERVICE: Service = Service {
    provider: Provider::GoogleTts,
    api_url: "https://texttospeech.googleapis.com",
    credential: Credential::Query("key"),
    detail: refusal::detail,
};

/// Réglages de l'adaptateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleTtsConfig {
    /// Dossier des WAV rendus, créé s'il manque. Chaque fichier appartient
    /// à l'appelant une fois rendu.
    pub output_dir: PathBuf,
}

impl GoogleTtsConfig {
    /// Les réglages, avec `output_dir`.
    #[must_use]
    pub const fn new(output_dir: PathBuf) -> Self {
        Self { output_dir }
    }
}

/// Synthèse par Google Cloud Text-to-Speech.
///
/// `Debug` masque la clé.
#[derive(Debug)]
pub struct GoogleTtsSynthesizer {
    transport: Transport,
    config: GoogleTtsConfig,
}

impl GoogleTtsSynthesizer {
    /// Le client vers `https://texttospeech.googleapis.com`, authentifié
    /// par `api_key`.
    ///
    /// # Errors
    ///
    /// [`Error::Unreachable`] si la pile TLS ne se construit pas.
    pub fn new(api_key: SecretString, config: GoogleTtsConfig) -> Result<Self, Error> {
        Self::with_endpoint(Endpoint::production(&SERVICE)?, api_key, config)
    }

    fn with_endpoint(
        endpoint: Endpoint,
        api_key: SecretString,
        config: GoogleTtsConfig,
    ) -> Result<Self, Error> {
        // Le client bloquant attend son fil d'exécuteur à la construction
        // comme il attend une réponse : hors de tout exécuteur aussi.
        let transport = off_the_runtime(|| Transport::new(SERVICE, endpoint, api_key))?;
        Ok(Self { transport, config })
    }
}

impl Synthesizer for GoogleTtsSynthesizer {
    /// Les voix du service dont une langue est `lang` ou la raffine.
    ///
    /// # Errors
    ///
    /// [`Error::Unauthorized`], [`Error::RateLimited`], [`Error::Timeout`],
    /// [`Error::Unreachable`], [`Error::ServiceRefused`],
    /// [`Error::ResponseTooLarge`], [`Error::UnexpectedResponse`].
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, Error> {
        off_the_runtime(|| catalog::voices(&self.transport, lang))
    }

    /// Un WAV à 48 kHz, mono, sous `config.output_dir`, sa durée lue dans
    /// son en-tête, son coût compté en caractères du texte.
    ///
    /// # Errors
    ///
    /// Celles de [`GoogleTtsSynthesizer::voices`], et
    /// [`Error::OutputUnwritable`] si le fichier ne s'écrit pas.
    fn synthesize(&self, req: SynthRequest) -> Result<SynthOutput, Error> {
        off_the_runtime(|| tts::synthesize(&self.transport, &self.config, &req))
    }
}
