//! Transcription locale par whisper.cpp (SV-096) : [`WhisperTranscriber`],
//! l'adaptateur du port [`Transcriber`], sans réseau une fois le modèle
//! dans le [`ModelStore`].
//!
//! L'audio est un WAV PCM 16 bits mono à 16 kHz, ce que `media` extrait
//! (SV-061) ; un autre format est refusé, pas converti (`wav.rs`). La
//! langue demandée est passée à whisper par sa seule langue ISO 639 ;
//! absente, whisper la détecte et la transcription porte ce qu'il a
//! trouvé (`language.rs`). Le moteur rend des centisecondes, des
//! probabilités `f32` et des tokens en octets (`engine.rs`) ; le domaine
//! reçoit des [`TimeRange`](svarog_timeline::TimeRange) exacts
//! (`time.rs`), des mots assemblés depuis les tokens (`words.rs`) et des
//! confiances au millième (`assemble.rs`).
//!
//! Les étapes, dans l'ordre où elles échouent le moins cher : la langue,
//! l'audio, puis le modèle — qui peut se télécharger —, puis le moteur.

use std::fs;
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::Arc;

use crate::error::Error;
use crate::models::ModelStore;
use crate::port::{TranscribeOptions, Transcriber};
use crate::transcript::Transcript;

use self::engine::Job;

mod assemble;
mod engine;
mod language;
mod onsets;
mod time;
mod wav;
mod words;

/// Échantillons par centiseconde, le pas de whisper, à 16 kHz.
const CENTISECOND_SAMPLES: usize = 160;

/// Transcrit par whisper.cpp, avec les modèles de `store`.
#[derive(Debug)]
pub struct WhisperTranscriber {
    store: Arc<ModelStore>,
    threads: NonZeroU16,
    gpu: bool,
}

impl WhisperTranscriber {
    /// Le transcripteur ; rien n'est chargé avant la première transcription.
    ///
    /// `threads` fils de calcul par transcription. `gpu` demande à
    /// whisper.cpp d'y calculer : sans effet tant que whisper-rs n'est
    /// compilé avec aucun backend GPU (`cuda`, `vulkan`, `metal`…), ce que
    /// la feature `whisper` ne fait pas — le calcul reste alors sur le CPU.
    #[must_use]
    pub fn new(store: Arc<ModelStore>, threads: NonZeroU16, gpu: bool) -> Self {
        Self {
            store,
            threads,
            gpu,
        }
    }
}

impl Transcriber for WhisperTranscriber {
    /// Transcrit un WAV PCM 16 bits mono à 16 kHz.
    ///
    /// # Errors
    ///
    /// [`Error::TranscriptionFailed`] pour une langue que whisper ne
    /// connaît pas, ou un échec du moteur ; [`Error::AudioUnreadable`] si
    /// `audio` ne se lit pas ou n'est pas au format attendu ; celles de
    /// [`ModelStore::ensure`] pour le modèle ; [`Error::ModelUnreadable`] si
    /// whisper.cpp ne le charge pas.
    fn transcribe(&self, audio: &Path, opts: TranscribeOptions) -> Result<Transcript, Error> {
        let requested = language::requested(opts.language.as_ref(), audio)?;
        let samples = samples(audio)?;
        let model = self.store.ensure(opts.model)?;
        let job = Job {
            model: &model,
            audio,
            language: requested,
            word_timestamps: opts.word_timestamps,
            threads: i32::from(self.threads.get()),
            gpu: self.gpu,
        };
        let output = engine::run(&job, &samples)?;
        let attacks = onsets::attacks(&samples, CENTISECOND_SAMPLES);
        let language = match opts.language {
            Some(tag) => tag,
            None => language::detected(output.language, audio)?,
        };
        let segments = output
            .segments
            .iter()
            .filter_map(|raw| assemble::segment(raw, opts.word_timestamps, &attacks).transpose())
            .collect::<Result<_, _>>()?;
        Ok(Transcript { language, segments })
    }
}

/// Les échantillons de `audio`, en flottants de `[-1, 1]` comme whisper les
/// prend.
fn samples(audio: &Path) -> Result<Vec<f32>, Error> {
    let unreadable = |detail: String| Error::AudioUnreadable {
        path: audio.to_path_buf(),
        detail,
    };
    let bytes = fs::read(audio).map_err(|error| unreadable(error.to_string()))?;
    let integers = wav::samples(&bytes).map_err(unreadable)?;
    let mut floats = vec![0.0; integers.len()];
    whisper_rs::convert_integer_to_float_audio(&integers, &mut floats)
        .map_err(|error| unreadable(error.to_string()))?;
    Ok(floats)
}
