//! Quel moteur de synthèse le serveur sert (SV-102), et quand il le
//! construit (SV-148) : `config.tts` le nomme, [`engine`] en fait la
//! fabrique que le serveur fera tourner au premier outil de parole, et
//! `build_synthesizer` le construit ce jour-là.
//!
//! Ici, et pas dans `speech` : la clé d'API d'un service distant se lit dans
//! l'environnement du processus et nulle part ailleurs
//! (docs/INGENIERIE.md § 7) ; le crate ne lit pas l'environnement, il reçoit
//! une [`SecretString`] déjà faite. Ici, et pas dans `platform` :
//! `platform` ne connaît aucun domaine, et un `Arc<dyn Synthesizer>` en est
//! un. Reste le câblage, seul à connaître les deux.
//!
//! **Le mode hors ligne se juge ici, dans la fabrique**, et pas à l'appel
//! de l'outil. Le câblage est le seul à savoir quels moteurs sortent sur le
//! réseau — `SynthesizerKind` le dit, le port `Synthesizer` non — et à
//! lire `config.offline` ; un refus rendu avant la construction garantit
//! que rien ne sort, puisqu'aucun client HTTP n'existe. Juger à l'appel
//! demanderait au crate `mcp` une table « moteur distant ou local » qu'il
//! n'a pas à tenir, et un moteur construit qu'il faudrait ensuite ne pas
//! appeler. L'état hors ligne étant fixé au démarrage, le refus se retient
//! comme les autres (`svarog_mcp::speech`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use svarog_mcp::{SpeechEngine, SynthesizerUnavailable};
use svarog_platform::config::{Config, SynthesizerKind};
use svarog_platform::paths::Paths;
use svarog_platform::secret::SecretString;
use svarog_speech::{
    ElevenLabsConfig, ElevenLabsSynthesizer, Error as SpeechError, GoogleTtsConfig,
    GoogleTtsSynthesizer, Provider, Synthesizer,
};

#[cfg(test)]
mod tests;

/// Variable où `ElevenLabs` (SV-100) attend sa clé.
const ELEVENLABS_API_KEY: &str = "ELEVENLABS_API_KEY";

/// Variable où Google Cloud TTS (SV-101) attend sa clé.
const GOOGLE_TTS_API_KEY: &str = "GOOGLE_TTS_API_KEY";

/// Variable qui choisit le moteur : ce qu'un refus de moteur non livré
/// nomme, pour qu'on sache quoi changer.
const TTS_VARIABLE: &str = "SVAROG_TTS";

/// Les valeurs de `SVAROG_TTS` dont ce binaire construit le moteur, telles
/// que la configuration les lit (`platform/config.rs`) : ce qu'un refus de
/// moteur non livré propose à la place. Le nom qu'un refus publie pour un
/// moteur (`eleven_labs`) n'en est pas une.
const SHIPPED: &[&str] = &["elevenlabs", "google-tts"];

/// Variable qui interdit le réseau : ce qu'un refus hors ligne nomme.
const OFFLINE_VARIABLE: &str = "SVAROG_OFFLINE";

/// Dossier des synthèses rendues, sous le cache.
///
/// Le `DiskCache` de `media` (SV-062) efface sous sa racine ce que son index
/// ne connaît pas : les deux racines restent disjointes, et le câblage est
/// le seul endroit qui les choisit toutes les deux.
const SYNTH_DIR: &str = "synth";

/// Ce que la fabrique retient de la configuration : le moteur, le réseau,
/// et où rendre. Pas la configuration entière, dont le reste — journal,
/// ffmpeg — ne la regarde pas.
#[derive(Debug, Clone)]
struct Wanted {
    kind: SynthesizerKind,
    offline: bool,
    output_dir: PathBuf,
}

/// Le moteur de parole que le serveur porte : rien de construit, rien de
/// lu dans l'environnement, la configuration retenue pour le premier outil
/// de parole.
///
/// `paths` est celui que `main.rs` a déjà résolu : la fabrique ne refait
/// pas une résolution qui a réussi au démarrage.
#[must_use]
pub fn engine(config: &Config, paths: &Paths) -> SpeechEngine {
    let wanted = wanted(config, paths);
    SpeechEngine::new(provider(config.tts), move || {
        build_synthesizer(&wanted, &crate::environment()).inspect_err(|error| {
            // Frontière (docs/INGENIERIE.md § 2.4) : le refus se retient,
            // il ne se dit donc qu'une fois. Il ne porte aucune clé : au
            // plus le nom de la variable où elle manque.
            tracing::warn!(%error, "moteur de synthèse indisponible");
        })
    })
}

fn wanted(config: &Config, paths: &Paths) -> Wanted {
    Wanted {
        kind: config.tts,
        offline: config.offline,
        output_dir: paths.cache.join(SYNTH_DIR),
    }
}

/// Le service que chaque moteur nomme, sans le construire.
const fn provider(kind: SynthesizerKind) -> Provider {
    match kind {
        SynthesizerKind::Piper => Provider::Piper,
        SynthesizerKind::ElevenLabs => Provider::ElevenLabs,
        SynthesizerKind::GoogleTts => Provider::GoogleTts,
    }
}

// L'environnement arrive en argument pour que les tests le posent sans y
// toucher : `std::env::set_var` est `unsafe` depuis l'édition 2024, et le
// workspace interdit `unsafe`.
fn build_synthesizer(
    wanted: &Wanted,
    env: &BTreeMap<String, String>,
) -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable> {
    let provider = provider(wanted.kind);
    match wanted.kind {
        SynthesizerKind::Piper => Err(SynthesizerUnavailable::NotShipped {
            provider,
            ticket: "SV-099",
            variable: TTS_VARIABLE,
            shipped: SHIPPED,
        }),
        // Avant la clé : hors ligne, une clé posée ne change rien, et
        // une clé absente dirait autre chose que la vraie cause.
        SynthesizerKind::ElevenLabs | SynthesizerKind::GoogleTts if wanted.offline => {
            Err(SynthesizerUnavailable::Offline {
                provider,
                variable: OFFLINE_VARIABLE,
            })
        }
        SynthesizerKind::ElevenLabs => elevenlabs(&wanted.output_dir, env),
        SynthesizerKind::GoogleTts => google_tts(&wanted.output_dir, env),
    }
}

fn elevenlabs(
    output_dir: &Path,
    env: &BTreeMap<String, String>,
) -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable> {
    let key = credential(env, Provider::ElevenLabs, ELEVENLABS_API_KEY)?;
    let config = ElevenLabsConfig::new(output_dir.to_path_buf());
    Ok(Arc::new(ElevenLabsSynthesizer::new(key, config)?))
}

fn google_tts(
    output_dir: &Path,
    env: &BTreeMap<String, String>,
) -> Result<Arc<dyn Synthesizer>, SynthesizerUnavailable> {
    let key = credential(env, Provider::GoogleTts, GOOGLE_TTS_API_KEY)?;
    let config = GoogleTtsConfig::new(output_dir.to_path_buf());
    Ok(Arc::new(GoogleTtsSynthesizer::new(key, config)?))
}

// Une variable vide n'est pas une clé : un shell qui exporte
// `ELEVENLABS_API_KEY=` n'en pose pas, et le service répondrait « refusée »
// sans dire laquelle manque.
fn credential(
    env: &BTreeMap<String, String>,
    provider: Provider,
    variable: &'static str,
) -> Result<SecretString, SpeechError> {
    env.get(variable)
        .filter(|key| !key.trim().is_empty())
        .map(SecretString::new)
        .ok_or(SpeechError::MissingCredential { provider, variable })
}
