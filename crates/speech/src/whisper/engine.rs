//! L'appel à whisper.cpp, par whisper-rs : charger le modèle, transcrire
//! les échantillons, relire segments et tokens tels quels — octets,
//! centisecondes, probabilités — pour que la traduction vers le domaine
//! (`assemble.rs`) se teste sans modèle.
//!
//! Un contexte par appel, rien de gardé entre deux : un cache de
//! contextes par taille, avec son verrou, attend qu'une mesure du
//! chargement le justifie (docs/INGENIERIE.md § 4.1) — elle n'est pas
//! faite, faute de modèle sur le poste où ceci s'écrit.

use std::ffi::c_int;
use std::path::{Path, PathBuf};

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperError,
    WhisperSegment,
};

use crate::error::Error;

use super::assemble::{self, RawSegment};
use super::time::Span;
use super::words::Token;

/// Ce qu'une transcription demande au moteur.
pub(super) struct Job<'a> {
    pub(super) model: &'a Path,
    pub(super) audio: &'a Path,
    /// Code ISO 639 de la langue ; `None` : la détecter.
    pub(super) language: Option<&'a str>,
    pub(super) word_timestamps: bool,
    pub(super) threads: c_int,
    pub(super) gpu: bool,
}

/// Ce que le moteur rend : ses segments, et le rang de la langue qu'il a
/// prise — détectée, ou celle demandée.
pub(super) struct Output {
    pub(super) segments: Vec<RawSegment>,
    pub(super) language: c_int,
}

/// Transcrit `samples`, en flottants de `[-1, 1]` à 16 kHz.
///
/// # Errors
///
/// [`Error::ModelUnreadable`] si whisper.cpp ne charge pas le modèle ;
/// [`Error::TranscriptionFailed`] s'il échoue ensuite.
pub(super) fn run(job: &Job<'_>, samples: &[f32]) -> Result<Output, Error> {
    let mut context = WhisperContextParameters::default();
    context.use_gpu(job.gpu);
    let context = WhisperContext::new_with_params(job.model, context).map_err(|error| {
        Error::ModelUnreadable {
            path: job.model.to_path_buf(),
            detail: error.to_string(),
        }
    })?;
    let failed = |error: WhisperError| failed(job.audio, &error);
    let mut state = context.create_state().map_err(failed)?;
    state.full(params(job), samples).map_err(failed)?;
    let eot = context.token_eot();
    let segments = state
        .as_iter()
        .map(|segment| read_segment(&segment, eot, job.audio))
        .collect::<Result<_, _>>()?;
    Ok(Output {
        segments,
        language: state.full_lang_id_from_state(),
    })
}

fn params<'a>(job: &Job<'a>) -> FullParams<'a, 'static> {
    // Le glouton, avec le `best_of` par défaut de whisper.cpp 1.8.3.
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 5 });
    params.set_n_threads(job.threads);
    // `None` : whisper.cpp détecte la langue, puis transcrit. Surtout pas
    // `set_detect_language(true)`, qui s'arrête après la détection.
    params.set_language(job.language);
    params.set_translate(false);
    params.set_token_timestamps(job.word_timestamps);
    // `print_realtime` écrit par `printf` sur la sortie standard, le canal
    // du serveur MCP ; il est éteint par défaut, il l'est ici par écrit,
    // avec le reste de ce que whisper.cpp affiche.
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params
}

fn read_segment(
    segment: &WhisperSegment<'_>,
    eot: c_int,
    audio: &Path,
) -> Result<RawSegment, Error> {
    let text = segment.to_bytes().map_err(|error| failed(audio, &error))?;
    let tokens = (0..segment.n_tokens())
        .filter_map(|index| segment.get_token(index))
        .map(|token| {
            let data = token.token_data();
            Ok(Token {
                text: token
                    .to_bytes()
                    .map_err(|error| failed(audio, &error))?
                    .to_vec(),
                // Les tokens spéciaux de whisper.cpp — fin de texte, début,
                // langues, tâches, horodatages — suivent tous le vocabulaire
                // du texte : leur identifiant vaut au moins celui de la fin.
                special: token.token_id() >= eot,
                span: Span::new(data.t0, data.t1),
                per_mille: assemble::per_mille(token.token_probability()),
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(RawSegment {
        text: text.to_vec(),
        span: Span::new(segment.start_timestamp(), segment.end_timestamp()),
        tokens,
    })
}

fn failed(audio: &Path, error: &WhisperError) -> Error {
    Error::TranscriptionFailed {
        path: PathBuf::from(audio),
        detail: error.to_string(),
    }
}
