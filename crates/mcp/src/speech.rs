//! Le moteur de synthèse que le binaire câble (SV-148) : construit au
//! premier outil de parole, une fois, et jamais au démarrage.
//!
//! Le binaire n'injecte pas un `Arc<dyn Synthesizer>` tout fait mais une
//! **fabrique**, parce que le construire peut refuser : `SVAROG_TTS` nomme
//! un moteur que ce binaire ne livre pas (Piper, le défaut), la clé d'un
//! service distant manque, ou `SVAROG_OFFLINE=1` interdit d'en joindre
//! un. Construit devant `initialize`, ce refus arrêterait un serveur qui
//! sert très bien le projet, les médias et le rendu à qui n'a posé aucune
//! clé. Construit au premier appel, il devient un refus d'outil nommé, que
//! l'agent lit et rapporte.
//!
//! **Le résultat se retient, succès comme échec.** Tout ce qui fait
//! échouer la fabrique est fixé pour la vie du processus : la
//! configuration est lue une fois au démarrage, et l'environnement où le
//! câblage lit la clé ne change pas de l'extérieur. Réessayer à chaque
//! appel referait le même travail — une pile TLS chaque fois — pour la
//! même réponse, et journaliserait la même erreur à chaque appel au lieu
//! d'une fois. C'est l'inverse du rendu (`render.rs`), dont la cause
//! d'échec — ffmpeg absent — peut cesser en cours de session.
//!
//! Le moteur que la configuration nomme est connu **sans** rien
//! construire ([`SpeechEngine::provider`]) : une synthèse déjà rendue se
//! retrouve à son nom, qui dépend du moteur, sans appeler la fabrique —
//! donc hors ligne aussi.
//!
//! **La transcription (SV-451) arrive toute faite**, par
//! [`SpeechEngine::with_transcriber`] : la construire ne refuse rien —
//! le magasin ne lit ses modèles qu'à la première transcription —, et
//! seul un binaire compilé avec whisper.cpp en a une. Sans elle, l'outil
//! qui transcrit refuse par `no_transcriber`, qui dit comment construire
//! un serveur qui transcrit.
//!
//! Ce crate ne connaît ni la configuration ni l'environnement
//! (`svarog-platform` n'en est pas une dépendance) : les noms de variables
//! qu'un refus publie lui arrivent du câblage, dans
//! [`SynthesizerUnavailable`], comme `MissingCredential` reçoit la sienne.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use serde_json::json;
use svarog_speech::{Provider, Synthesizer, Transcriber};

use crate::error::adapter::{NO_SYNTHESIZER, NO_TRANSCRIBER, OFFLINE};
use crate::error::speech::provider_name;
use crate::error::{ToolError, tool_error};

#[cfg(test)]
mod tests;

/// Ce qui construit le moteur, au premier besoin.
type Factory = dyn Fn() -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable> + Send + Sync;

/// Le moteur de synthèse du serveur, construit à la demande.
pub struct SpeechEngine {
    provider: Provider,
    factory: Box<Factory>,
    built: OnceLock<Result<Arc<dyn Synthesizer>, SynthesizerUnavailable>>,
    /// Le tour de parole ([`SpeechEngine::turn`]) : il ne garde aucune
    /// donnée, seulement l'ordre des synthèses.
    turn: Mutex<()>,
    /// Le moteur de transcription, si le binaire en livre un.
    transcriber: Option<Arc<dyn Transcriber>>,
}

impl SpeechEngine {
    /// Le moteur `provider`, que `factory` construira au premier appel de
    /// [`SpeechEngine::synthesizer`] et jamais avant.
    pub fn new(
        provider: Provider,
        factory: impl Fn() -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            provider,
            factory: Box::new(factory),
            built: OnceLock::new(),
            turn: Mutex::new(()),
            transcriber: None,
        }
    }

    /// Le même moteur, qui transcrit par `transcriber` (SV-451).
    #[must_use]
    pub fn with_transcriber(mut self, transcriber: Arc<dyn Transcriber>) -> Self {
        self.transcriber = Some(transcriber);
        self
    }

    /// Le moteur de transcription.
    ///
    /// # Errors
    ///
    /// `no_transcriber` si le binaire n'en livre pas.
    pub(crate) fn transcriber(&self) -> Result<Arc<dyn Transcriber>, ToolError> {
        self.transcriber.clone().ok_or_else(|| {
            tool_error(
                NO_TRANSCRIBER,
                "ce serveur ne transcrit pas : il est construit sans whisper.cpp ; \
                 `just app` construit un serveur qui transcrit \
                 (feature `whisper` de svarog-mcp-server)",
            )
            .with_details(json!({ "feature": "whisper" }))
        })
    }

    /// Le tour de parole : tant que la garde vit, aucune autre synthèse ne
    /// commence.
    ///
    /// Sans lui, deux appels identiques et concurrents paieraient deux fois
    /// la même phrase : chacun verrait l'autre fichier absent avant qu'il ne
    /// soit rangé. Sous le tour, le second trouve celui du premier. Une
    /// synthèse à la fois ménage aussi le forfait du propriétaire, qu'une
    /// rafale d'appels parallèles viderait d'un coup.
    ///
    /// Bloquant, comme la synthèse qu'il ordonne : à prendre hors de
    /// l'exécuteur.
    pub(crate) fn turn(&self) -> MutexGuard<'_, ()> {
        // Le verrou ne garde aucune donnée : une synthèse qui a paniqué en
        // le tenant n'a rien laissé d'incohérent derrière elle, et le tour
        // se reprend tel quel.
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Le moteur que la configuration nomme, sans rien construire.
    #[must_use]
    pub const fn provider(&self) -> &Provider {
        &self.provider
    }

    /// Le moteur, construit au premier appel et le même ensuite.
    ///
    /// Synchrone : la fabrique du binaire ne joint aucun réseau, mais elle
    /// peut assembler une pile TLS. Deux premiers appels concurrents ne la
    /// lancent qu'une fois, le second **bloqué** jusqu'à ce que le premier
    /// finisse : depuis une tâche, l'appeler hors de l'exécuteur, avec la
    /// synthèse qui suit (`spawn_blocking`).
    ///
    /// # Errors
    ///
    /// [`SynthesizerUnavailable`], le même à chaque appel une fois la
    /// fabrique en échec (voir l'en-tête).
    pub fn synthesizer(&self) -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable> {
        self.built.get_or_init(|| (self.factory)()).clone()
    }
}

// La fabrique est une fermeture et le moteur un `dyn` : rien à dériver.
// Ce qui se lit d'un moteur est lequel, et s'il est déjà construit.
impl fmt::Debug for SpeechEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpeechEngine")
            .field("provider", &self.provider)
            .field("built", &self.built.get().map(Result::is_ok))
            .field("transcribes", &self.transcriber.is_some())
            .finish_non_exhaustive()
    }
}

/// Ce qui empêche le moteur de synthèse de naître.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SynthesizerUnavailable {
    /// Le moteur que la configuration nomme n'a pas d'adaptateur dans ce
    /// binaire.
    #[error(
        "moteur de synthèse {provider:?} indisponible avant {ticket} ; {variable} admet : {}",
        .shipped.join(", ")
    )]
    NotShipped {
        /// Moteur demandé.
        provider: Provider,
        /// Ticket qui le livrera.
        ticket: &'static str,
        /// Variable d'environnement qui choisit le moteur.
        variable: &'static str,
        /// Les valeurs de `variable` que ce binaire sert, écrites comme la
        /// variable les lit. Le nom publié d'un moteur (`eleven_labs`)
        /// n'en est pas une : recopié dans la variable, il empêcherait le
        /// serveur de démarrer.
        shipped: &'static [&'static str],
    },
    /// Hors ligne, un moteur distant ne se construit pas : rien ne
    /// sortirait sur le réseau.
    #[error("{provider:?} : service distant, refusé hors ligne")]
    Offline {
        /// Moteur demandé.
        provider: Provider,
        /// Variable d'environnement qui interdit le réseau.
        variable: &'static str,
    },
    /// L'adaptateur a refusé de se construire : clé absente
    /// (`MissingCredential`, qui nomme sa variable), pile TLS.
    #[error("{0}")]
    Adapter(#[from] svarog_speech::Error),
}

impl From<SynthesizerUnavailable> for ToolError {
    fn from(error: SynthesizerUnavailable) -> Self {
        let message = error.to_string();
        match error {
            // Le moteur, la variable à changer et les valeurs qu'elle
            // admet ici, jamais le ticket : un identifiant de backlog n'est
            // pas une valeur que l'agent recopie.
            SynthesizerUnavailable::NotShipped {
                provider,
                variable,
                shipped,
                ..
            } => tool_error(NO_SYNTHESIZER, message).with_details(json!({
                "provider": provider_name(&provider),
                "variable": variable,
                "accepted": shipped,
            })),
            SynthesizerUnavailable::Offline { provider, variable } => tool_error(OFFLINE, message)
                .with_details(json!({
                    "provider": provider_name(&provider),
                    "variable": variable,
                })),
            // La table du domaine : `missing_credential` y nomme la
            // variable où la clé manque, jamais une valeur.
            SynthesizerUnavailable::Adapter(source) => Self::from(source),
        }
    }
}
