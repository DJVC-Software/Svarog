//! Le fil vers un service distant, commun aux adaptateurs `ElevenLabs`
//! (SV-100) et Google TTS (SV-101) : un client bloquant, la clé qui ne
//! quitte jamais sa [`SecretString`], et la politique de
//! docs/INGENIERIE.md § 7 — hôte fixé, délai de 60 s par requête, réponse
//! plafonnée à 50 Mio, trois essais quand le service limite le débit avec
//! l'attente lue dans `Retry-After` (`retry.rs`), pile TLS explicite
//! (`tls.rs`). Ce que le service et le réseau répondent d'autre devient une
//! variante d'[`Error`] (`status.rs`), sans jamais la clé.
//!
//! Chaque adaptateur décrit son [`Service`] : qui il est, son hôte, où il
//! lit la clé — un en-tête pour `ElevenLabs`, un paramètre d'URL pour
//! Google — et comment il écrit un refus. Le [`Transport`]
//! (`transport.rs`) fait le reste, pareil pour tous : la clé part dans
//! chaque requête depuis la [`SecretString`], le journal n'écrit que le
//! chemin, et une erreur qui la citerait — le réseau répète l'URL, un
//! mandataire aussi — en est expurgée avant de sortir.
//!
//! Le port est synchrone et le client aussi (`reqwest::blocking`), qui tient
//! son propre exécuteur sur un fil à lui. Il refuse de bloquer un fil
//! d'exécuteur tokio — il y panique en debug, à la construction comme à
//! chaque requête — alors qu'un `Arc<dyn Synthesizer>` se construit dans un
//! `main` asynchrone et s'appelle depuis une tâche : [`off_the_runtime`]
//! déporte alors le travail sur un fil dédié, avec le journal du fil
//! appelant. Depuis une tâche tokio, `spawn_blocking` reste la bonne
//! manière, comme pour tout port synchrone et long.
//!
//! Le téléchargement des modèles whisper (`models/download.rs`) emprunte
//! la pile TLS, [`off_the_runtime`] et `status::describe` ; le reste —
//! clé, reprise, plafond — est aux services.

use std::time::Duration;

use reqwest::Url;
use reqwest::header::HeaderMap;

use crate::error::Error;
use crate::voice::Provider;

#[cfg(test)]
pub(crate) mod journal;
mod retry;
pub(crate) mod status;
pub(crate) mod tls;
mod transport;

pub(crate) use self::transport::Transport;

/// Délai d'une requête : connexion, envoi, lecture de la réponse.
const TIMEOUT: Duration = Duration::from_secs(60);
/// Plafond d'une réponse : un MP3 ou un WAV de cinq mille caractères pèse
/// quelques Mio, un catalogue de voix moins.
const MAX_RESPONSE_BYTES: u64 = 50 * 1024 * 1024;
/// Requêtes envoyées au plus quand le service limite le débit.
const ATTEMPTS: u32 = 3;

/// Ce qu'un adaptateur dit de son service au transport.
#[derive(Debug, Clone)]
pub(crate) struct Service {
    /// Qui répond : nommé dans chaque erreur et chaque ligne de journal.
    pub(crate) provider: Provider,
    /// Hôte du service, fixé (docs/INGENIERIE.md § 7).
    pub(crate) api_url: &'static str,
    /// Où le service lit la clé.
    pub(crate) credential: Credential,
    /// Le message d'un corps de refus, dans la forme que le service
    /// documente ; `None` quand le corps ne l'a pas, et le début du corps
    /// en tient lieu. Il ne voit jamais un 401 ni un 403.
    pub(crate) detail: fn(&[u8]) -> Option<String>,
}

/// Où la clé part dans une requête.
///
/// Chaque variante est construite par l'adaptateur qui lit la clé là ;
/// sans lui, elle reste, et les tests du transport la couvrent dans toute
/// combinaison de features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Credential {
    /// Dans l'en-tête nommé, marqué sensible : `Debug` ne le montre pas.
    #[cfg_attr(not(feature = "elevenlabs"), allow(dead_code))]
    Header(&'static str),
    /// Dans le paramètre d'URL nommé. L'URL entière devient un secret : le
    /// journal n'en écrit que le chemin, et une erreur qui la répète est
    /// expurgée.
    #[cfg_attr(not(feature = "google-tts"), allow(dead_code))]
    Query(&'static str),
}

/// Où et sous quelles bornes parler au service. La production est fixée ;
/// les tests visent un serveur factice avec des bornes courtes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Endpoint {
    pub(crate) base_url: Url,
    pub(crate) timeout: Duration,
    pub(crate) max_response_bytes: u64,
    pub(crate) attempts: u32,
}

impl Endpoint {
    /// L'hôte de `service`, sous ses bornes de production.
    ///
    /// # Errors
    ///
    /// [`Error::Unreachable`] si l'hôte fixé ne s'analyse pas : impossible
    /// avec une constante, gardé plutôt que de paniquer.
    pub(crate) fn production(service: &Service) -> Result<Self, Error> {
        let base_url = Url::parse(service.api_url).map_err(|source| Error::Unreachable {
            provider: service.provider.clone(),
            detail: format!("hôte fixé invalide : {source}"),
        })?;
        Ok(Self {
            base_url,
            timeout: TIMEOUT,
            max_response_bytes: MAX_RESPONSE_BYTES,
            attempts: ATTEMPTS,
        })
    }
}

/// Une réponse acceptée : ses en-têtes et son corps, sous le plafond.
pub(crate) struct Reply {
    /// Lus par `ElevenLabs` pour `character-cost` ; Google n'y écrit rien
    /// que l'adaptateur lise.
    #[cfg_attr(not(feature = "elevenlabs"), allow(dead_code))]
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
}

/// Exécute `work` hors de tout exécuteur tokio : sur place s'il n'y en a
/// pas, sinon sur un fil dédié qui hérite du journal du fil appelant —
/// un nouveau fil n'a pas d'abonné `tracing` par défaut.
pub(crate) fn off_the_runtime<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    if tokio::runtime::Handle::try_current().is_err() {
        return work();
    }
    let dispatch = tracing::dispatcher::get_default(Clone::clone);
    std::thread::scope(|scope| {
        let handle = scope.spawn(move || tracing::dispatcher::with_default(&dispatch, work));
        match handle.join() {
            Ok(result) => result,
            // Le fil n'exécute que `work`, qui ne panique pas hors d'un
            // bogue : le relancer ici le rend visible là où il a été
            // appelé, plutôt que de le maquiller en erreur.
            Err(payload) => std::panic::resume_unwind(payload),
        }
    })
}
