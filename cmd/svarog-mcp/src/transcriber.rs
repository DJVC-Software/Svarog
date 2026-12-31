//! La transcription que le serveur sert (SV-451) : whisper.cpp, avec les
//! modèles du magasin de SV-095 sous `<données>/models`, téléchargés une
//! fois depuis l'hôte fixé, puis lus sans réseau.
//!
//! Derrière la feature `whisper` de ce binaire : whisper.cpp se compile en
//! C++, avec `CMake` et `libclang`, plusieurs minutes que la CI et les autres
//! crates n'ont pas à payer. `just app` la construit ; sans elle, l'outil
//! qui transcrit refuse par `no_transcriber`, qui le dit.
//!
//! Hors ligne (`SVAROG_OFFLINE=1`), le magasin ne télécharge rien : un
//! modèle absent est `model_missing`, dont le message dit où le poser.

use svarog_mcp::SpeechEngine;
use svarog_platform::config::Config;
use svarog_platform::paths::Paths;

/// Le moteur de parole, qui transcrit si ce binaire a whisper.cpp.
#[cfg(feature = "whisper")]
pub fn transcribing(engine: SpeechEngine, config: &Config, paths: &Paths) -> SpeechEngine {
    use std::num::NonZeroU16;
    use std::sync::Arc;

    use svarog_speech::{ModelStore, Network, WhisperTranscriber};

    let network = if config.offline {
        Network::Offline
    } else {
        Network::Online
    };
    let store = Arc::new(ModelStore::new(paths.data.join(MODELS_DIR), network));
    // La moitié des cœurs : la transcription bloque un fil d'outil, pas
    // le poste entier, et le rendu peut tourner en même temps.
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    let threads =
        NonZeroU16::new(u16::try_from(cores / 2).unwrap_or(1).max(1)).unwrap_or(NonZeroU16::MIN);
    engine.with_transcriber(Arc::new(WhisperTranscriber::new(store, threads, false)))
}

/// Le moteur de parole tel quel : ce binaire ne transcrit pas.
#[cfg(not(feature = "whisper"))]
pub fn transcribing(engine: SpeechEngine, _config: &Config, _paths: &Paths) -> SpeechEngine {
    engine
}

/// Le dossier des modèles whisper, sous les données : à conserver, pas
/// sous le cache (`speech/models.rs`).
#[cfg(feature = "whisper")]
const MODELS_DIR: &str = "models";
