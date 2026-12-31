//! Configuration : fichier TOML optionnel, puis variables d'environnement.
//!
//! Aucun accès global : [`Config::load`] reçoit ses sources et rend une valeur
//! que le binaire injecte. Une variable prime sur le fichier, qui prime sur le
//! défaut : on corrige un réglage sans éditer le fichier.
//!
//! Variables lues : `RUST_LOG` (seule hors `SVAROG_*`, par convention de
//! l'écosystème `tracing`), `SVAROG_OFFLINE`, `SVAROG_TTS`,
//! `SVAROG_LOG_FORMAT`, `SVAROG_CACHE_DIR`, `SVAROG_DATA_DIR`,
//! `SVAROG_LOG_DIR`, `SVAROG_FFMPEG_DIR`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::Deserialize;

use crate::log::{LogConfig, UnknownFormat};
use crate::paths::PathOverrides;

const ENV_LOG_FILTER: &str = "RUST_LOG";
const ENV_OFFLINE: &str = "SVAROG_OFFLINE";
const ENV_TTS: &str = "SVAROG_TTS";
const ENV_LOG_FORMAT: &str = "SVAROG_LOG_FORMAT";
const ENV_CACHE_DIR: &str = "SVAROG_CACHE_DIR";
const ENV_DATA_DIR: &str = "SVAROG_DATA_DIR";
const ENV_LOG_DIR: &str = "SVAROG_LOG_DIR";
const ENV_FFMPEG_DIR: &str = "SVAROG_FFMPEG_DIR";

/// Réglages de la plateforme, injectés dans les binaires et les adaptateurs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// `SVAROG_OFFLINE=1` ou `offline = true` : rien ne sort sur le réseau
    /// que la machine n'ait déjà. Le câblage en fait `Network::Offline`
    /// pour le magasin de modèles whisper (`speech`, SV-095) : un modèle
    /// absent est dit tel, pas téléchargé.
    pub offline: bool,
    /// `SVAROG_TTS=elevenlabs` ou `tts = "elevenlabs"` : quel moteur de
    /// synthèse le câblage d'un binaire construit (SV-102). Seul le moteur
    /// est nommé ici ; sa clé d'API reste dans l'environnement
    /// (docs/INGENIERIE.md § 7).
    pub tts: SynthesizerKind,
    /// Table `[log]`.
    pub log: LogConfig,
    /// Table `[paths]`.
    pub paths: PathOverrides,
}

/// Moteur de synthèse vocale, parmi les adaptateurs du crate `speech`.
///
/// La configuration le nomme ; c'est le câblage (SV-102) qui en fait un
/// `Arc<dyn Synthesizer>`, parce que lui seul connaît l'environnement où
/// une clé d'API se lit et les répertoires où une synthèse se rend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum SynthesizerKind {
    /// Piper, local (SV-099) : le défaut, parce qu'il ne demande ni clé ni
    /// réseau — un poste sans rien de posé synthétise.
    #[default]
    Piper,
    /// `ElevenLabs`, service distant (SV-100).
    ElevenLabs,
    /// Google Cloud Text-to-Speech, service distant (SV-101).
    GoogleTts,
}

impl FromStr for SynthesizerKind {
    type Err = UnknownSynthesizer;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "piper" => Ok(Self::Piper),
            "elevenlabs" => Ok(Self::ElevenLabs),
            "google-tts" => Ok(Self::GoogleTts),
            other => Err(UnknownSynthesizer(other.to_owned())),
        }
    }
}

// Un seul analyseur pour le TOML et l'environnement : serde passe par `FromStr`.
impl TryFrom<String> for SynthesizerKind {
    type Error = UnknownSynthesizer;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        name.parse()
    }
}

/// Nom de moteur hors de `piper`, `elevenlabs`, `google-tts`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("moteur de synthèse inconnu « {0} » (attendu : piper, elevenlabs, google-tts)")]
pub struct UnknownSynthesizer(pub String);

/// D'où lire la configuration. Le binaire remplit ; rien n'est lu ici.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Sources {
    /// Variables d'environnement, telles que `std::env::vars()` les rend.
    pub env: BTreeMap<String, String>,
    /// Fichier TOML. `None` : défauts. Un chemin donné doit exister.
    pub file: Option<PathBuf>,
}

// L'environnement contient des clés d'API : `Debug` n'en montre que les noms,
// jamais les valeurs (docs/INGENIERIE.md § 7).
impl fmt::Debug for Sources {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sources")
            .field("env", &self.env.keys().collect::<Vec<_>>())
            .field("file", &self.file)
            .finish()
    }
}

/// Échec de chargement.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le fichier donné ne se lit pas.
    #[error("lire la configuration {} : {source}", path.display())]
    Read {
        /// Fichier demandé.
        path: PathBuf,
        /// Détail du système.
        source: std::io::Error,
    },
    /// Le fichier n'est pas un TOML conforme au schéma.
    #[error("analyser la configuration {} : {source}", path.display())]
    Parse {
        /// Fichier demandé.
        path: PathBuf,
        /// Détail de l'analyseur, avec la clé fautive.
        source: toml::de::Error,
    },
    /// `SVAROG_LOG_FORMAT` porte un nom de format inconnu.
    #[error("{}={value} : {source}", ENV_LOG_FORMAT)]
    LogFormat {
        /// Valeur refusée.
        value: String,
        /// Noms admis.
        source: UnknownFormat,
    },
    /// `SVAROG_OFFLINE` porte autre chose que `1` ou `0`.
    #[error("{}={value} : attendu 1 ou 0", ENV_OFFLINE)]
    Offline {
        /// Valeur refusée.
        value: String,
    },
    /// `SVAROG_TTS` porte un nom de moteur inconnu.
    #[error("{}={value} : {source}", ENV_TTS)]
    Tts {
        /// Valeur refusée.
        value: String,
        /// Noms admis.
        source: UnknownSynthesizer,
    },
}

impl Config {
    /// Lit le fichier s'il est donné, puis applique l'environnement par-dessus.
    ///
    /// # Errors
    ///
    /// [`Error::Read`] ou [`Error::Parse`] pour le fichier, [`Error::LogFormat`],
    /// [`Error::Offline`] ou [`Error::Tts`] pour une variable invalide.
    pub fn load(sources: &Sources) -> Result<Self, Error> {
        let mut config = match &sources.file {
            Some(path) => Self::from_file(path)?,
            None => Self::default(),
        };
        config.apply_env(&sources.env)?;
        Ok(config)
    }

    fn from_file(path: &Path) -> Result<Self, Error> {
        let text = fs::read_to_string(path).map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&text).map_err(|source| Error::Parse {
            path: path.to_path_buf(),
            source,
        })
    }

    fn apply_env(&mut self, env: &BTreeMap<String, String>) -> Result<(), Error> {
        if let Some(value) = env.get(ENV_OFFLINE) {
            self.offline = offline_flag(value)?;
        }
        if let Some(value) = env.get(ENV_TTS) {
            self.tts = value.parse().map_err(|source| Error::Tts {
                value: value.clone(),
                source,
            })?;
        }
        if let Some(filter) = env.get(ENV_LOG_FILTER) {
            self.log.filter.clone_from(filter);
        }
        if let Some(value) = env.get(ENV_LOG_FORMAT) {
            self.log.format = value.parse().map_err(|source| Error::LogFormat {
                value: value.clone(),
                source,
            })?;
        }
        let slots = [
            (ENV_CACHE_DIR, &mut self.paths.cache),
            (ENV_DATA_DIR, &mut self.paths.data),
            (ENV_LOG_DIR, &mut self.paths.logs),
            (ENV_FFMPEG_DIR, &mut self.paths.ffmpeg),
        ];
        for (name, slot) in slots {
            if let Some(value) = env.get(name) {
                *slot = Some(PathBuf::from(value));
            }
        }
        Ok(())
    }
}

// `1` et `0` seulement : un shell pose `SVAROG_OFFLINE=1`, et une valeur
// qu'on ne lit pas serait un mode en ligne silencieux là où l'utilisateur
// a demandé l'inverse.
fn offline_flag(value: &str) -> Result<bool, Error> {
    match value {
        "1" => Ok(true),
        "0" => Ok(false),
        other => Err(Error::Offline {
            value: other.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests;
