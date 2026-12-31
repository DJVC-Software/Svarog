//! Les sources du mix en direct (SV-469) : le son de chaque média qu'un
//! clip mixé par la fenêtre lit, décodé une fois en WAV 48 kHz stéréo
//! 16 bits, la forme du rendu.
//!
//! **Par le cache des médias**, sous l'empreinte du fichier
//! ([`ProjectService::media_audio`](svarog_project::ProjectService::media_audio),
//! SV-451) : une source décodée l'est pour tous les projets qui la lisent,
//! et pour toujours, tant que le cache la garde.
//!
//! **Hors de l'appel** : un décodage tient le verrou du projet, comme la
//! transcription qui passe par le même cache, mais pas l'op `play`, qui
//! répond tout de suite. Il part sur la réserve bloquante, une fois par
//! source ; l'appel suivant le trouve fini. Le décodage d'un fichier de
//! plusieurs minutes prend une seconde ou deux.
//!
//! **Le même rééchantillonneur que le rendu** : `-ac 2 -ar 48000` passe
//! par `swresample` comme l'`aresample` du graphe, si bien que la source
//! décodée et la branche du rendu donnent les mêmes échantillons, un
//! média mono compris (`render/compile/audio.rs`).

use std::collections::HashMap;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use svarog_media::{AudioFormat, AudioSpec, MediaIndex};
use svarog_timeline::MediaId;

use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;

/// Où en est le décodage de chaque source, par empreinte de son fichier.
#[derive(Debug, Default)]
pub(super) struct Extracts {
    states: Mutex<HashMap<String, Extract>>,
}

/// Où en est le décodage d'une source.
#[derive(Debug, Clone)]
enum Extract {
    /// Il tourne.
    Running,
    /// Fini, dans ce fichier.
    Done(PathBuf),
    /// Refusé ; dit une fois, puis réessayé à l'appel suivant.
    Failed(ToolError),
}

/// Une source du mix : son média, et son fichier une fois décodé.
pub(super) type Source = (MediaId, Option<PathBuf>);

impl SvarogServer {
    /// Où en est la source de chaque média de `ids`, lus dans `media` :
    /// celles qui manquent lancées.
    ///
    /// # Errors
    ///
    /// Le refus d'un décodage fini depuis l'appel précédent : un média
    /// sans son, un fichier disparu.
    pub(super) fn sources(
        &self,
        ids: &[MediaId],
        media: &MediaIndex,
    ) -> Result<Vec<Source>, ToolFailure> {
        let mut sources = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(key) = key(media, id) else {
                continue;
            };
            let file = match self.extract_state(&key) {
                Some(Extract::Done(file)) if file.is_file() => Some(file),
                Some(Extract::Running) => None,
                Some(Extract::Failed(refusal)) => {
                    self.forget(&key);
                    return Err(refusal.into());
                }
                Some(Extract::Done(_)) | None => {
                    self.launch(id, key);
                    None
                }
            };
            sources.push((id, file));
        }
        Ok(sources)
    }

    /// L'état du décodage de `key`.
    fn extract_state(&self, key: &str) -> Option<Extract> {
        let states = self.reels().extracts.states.lock();
        states
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    /// Le décodage de `key` oublié.
    fn forget(&self, key: &str) {
        let states = self.reels().extracts.states.lock();
        states.unwrap_or_else(PoisonError::into_inner).remove(key);
    }

    /// Le décodage du média `id`, d'empreinte `key`, lancé hors de
    /// l'exécuteur.
    fn launch(&self, id: MediaId, key: String) {
        let set = |server: &Self, key: String, state: Extract| {
            let states = server.reels().extracts.states.lock();
            states
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key, state);
        };
        set(self, key.clone(), Extract::Running);
        let server = self.clone();
        tokio::task::spawn_blocking(move || match server.decoded(id, &key) {
            Some(state) => set(&server, key, state),
            None => server.forget(&key),
        });
    }

    /// Le média `id` décodé, s'il est encore celui d'empreinte `key` ;
    /// `None` si le projet a changé entre-temps.
    fn decoded(&self, id: MediaId, key: &str) -> Option<Extract> {
        let mut service = self.project().ok()?;
        if self::key(service.media().index(), id).as_deref() != Some(key) {
            return None;
        }
        Some(match service.media_audio(id, mix_spec()) {
            Ok(file) => Extract::Done(file),
            Err(error) => Extract::Failed(ToolError::from(error)),
        })
    }
}

/// L'empreinte du fichier du média `id` de `media`, en hexadécimal.
fn key(media: &MediaIndex, id: MediaId) -> Option<String> {
    let entry = media.entry(id)?;
    let written = serde_json::to_vec(&entry.fingerprint).ok()?;
    Some(blake3::hash(&written).to_hex()[..32].to_owned())
}

/// La forme des sources : celle de la sortie du rendu.
fn mix_spec() -> AudioSpec {
    let (Some(sample_rate), Some(channels)) = (NonZeroU32::new(48_000), NonZeroU8::new(2)) else {
        unreachable!("deux constantes non nulles")
    };
    AudioSpec {
        sample_rate,
        channels,
        format: AudioFormat::Wav,
    }
}
