//! `WhisperTranscriber` par son port, depuis l'extérieur du crate.
//!
//! Sans modèle, ce qui se refuse avant le moteur : une langue que whisper
//! ne connaît pas, un WAV qui n'est pas du 16 kHz mono, un modèle absent
//! d'un magasin hors ligne. Les WAV sont écrits octet par octet dans un
//! dossier temporaire, rien de binaire n'est dans le dépôt.
//!
//! Le critère de SV-096 — « Bonjour, ceci est un test » transcrit à 20 %
//! de WER au plus, langue détectée `fr` — demande un vrai modèle et une
//! voix enregistrée, ni l'un ni l'autre dans le dépôt : son test est
//! ignoré par défaut et lit ses deux ressources dans l'environnement.
//!
//! ```text
//! SVAROG_WHISPER_MODELS=<dossier contenant ggml-small.bin> \
//! SVAROG_WHISPER_FIXTURE=<WAV 16 kHz mono de la phrase> \
//! cargo test -p svarog-speech --features whisper --test whisper -- --ignored
//! ```
//!
//! `SVAROG_WHISPER_MODEL` choisit une autre taille (`Tiny`… `Large`,
//! `Small` par défaut). Le dossier est un `ModelStore` hors ligne : le
//! modèle y est vérifié contre sa somme, jamais téléchargé. Sans ces
//! variables, le test échoue en disant laquelle manque.

#![cfg(feature = "whisper")]

use std::env;
use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU16;
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::thread;

use svarog_speech::{
    Error, LanguageTag, ModelSize, ModelStore, Network, Segment, TranscribeOptions, Transcriber,
    WhisperTranscriber,
};

type TestResult = Result<(), Box<dyn StdError>>;

/// La phrase du critère d'acceptation.
const REFERENCE: &str = "Bonjour, ceci est un test";

/// Un dossier à ce test, vide.
fn temp_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = env::temp_dir().join(format!("svarog-whisper-{}-{name}", process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Un WAV PCM 16 bits de `seconds` secondes de silence.
fn wav(channels: u16, rate: u32, seconds: u32) -> Vec<u8> {
    let data_len = rate * seconds * 2 * u32::from(channels);
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
    bytes.extend_from_slice(&(2 * channels).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(bytes.len() + data_len as usize, 0);
    bytes
}

fn offline(dir: PathBuf) -> WhisperTranscriber {
    let store = Arc::new(ModelStore::new(dir, Network::Offline));
    WhisperTranscriber::new(store, NonZeroU16::MIN, false)
}

fn detect(model: ModelSize) -> TranscribeOptions {
    TranscribeOptions {
        language: None,
        model,
        word_timestamps: true,
    }
}

#[test]
fn a_language_whisper_does_not_know_is_refused_before_the_audio_is_read() -> TestResult {
    let dir = temp_dir("language")?;
    let missing = dir.join("absent.wav");
    let opts = TranscribeOptions {
        language: Some(LanguageTag::parse("tlh")?),
        ..detect(ModelSize::Tiny)
    };
    let refused = offline(dir.clone()).transcribe(&missing, opts);
    assert_eq!(
        refused,
        Err(Error::TranscriptionFailed {
            path: missing,
            detail: "langue « tlh » inconnue de whisper".to_owned(),
        })
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_wav_that_is_not_16_khz_mono_is_refused_before_the_model() -> TestResult {
    let dir = temp_dir("format")?;
    let audio = dir.join("stéréo 44,1 kHz.wav");
    fs::write(&audio, wav(2, 44_100, 1))?;
    let refused = offline(dir.clone()).transcribe(&audio, detect(ModelSize::Tiny));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err(format!(
            "lire {} : WAV PCM 16 bits, 44100 Hz, 2 canaux ; attendu PCM 16 bits, 16000 Hz, 1 canal",
            audio.display()
        ))
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_model_absent_from_an_offline_store_is_named_with_its_path() -> TestResult {
    let dir = temp_dir("model")?;
    let audio = dir.join("voix.wav");
    fs::write(&audio, wav(1, 16_000, 1))?;
    let refused = offline(dir.clone()).transcribe(&audio, detect(ModelSize::Base));
    assert_eq!(
        refused,
        Err(Error::ModelMissing {
            size: ModelSize::Base,
            path: dir.join("ggml-base.bin"),
        })
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
#[ignore = "demande un modèle whisper et une voix enregistrée, absents du dépôt : voir l'en-tête"]
fn french_speech_is_transcribed_within_twenty_percent_wer_and_detected_as_french() -> TestResult {
    let models = env::var_os("SVAROG_WHISPER_MODELS").ok_or("SVAROG_WHISPER_MODELS absente")?;
    let fixture = env::var_os("SVAROG_WHISPER_FIXTURE").ok_or("SVAROG_WHISPER_FIXTURE absente")?;
    let model = match env::var("SVAROG_WHISPER_MODEL") {
        Ok(size) => serde_json::from_str(&format!("\"{size}\""))?,
        Err(_) => ModelSize::Small,
    };
    let threads = thread::available_parallelism()
        .ok()
        .and_then(|n| u16::try_from(n.get()).ok())
        .and_then(NonZeroU16::new)
        .unwrap_or(NonZeroU16::MIN);
    let store = Arc::new(ModelStore::new(PathBuf::from(models), Network::Offline));
    let transcriber = WhisperTranscriber::new(store, threads, false);
    let transcript = transcriber.transcribe(&PathBuf::from(fixture), detect(model))?;
    let heard: Vec<&str> = transcript.segments.iter().map(Segment::text).collect();
    let heard = heard.join(" ");
    let (errors, words) = word_errors(REFERENCE, &heard);
    assert_eq!(transcript.language.as_str(), "fr", "« {heard} »");
    assert!(
        errors * 100 <= words * 20,
        "WER {errors}/{words} : « {heard} »"
    );
    let timed = transcript.segments.iter().flat_map(Segment::words).count();
    assert!(timed >= words - errors, "{timed} mots horodatés");
    Ok(())
}

/// Distance d'édition en mots entre `reference` et `heard`, sans casse ni
/// ponctuation, et le nombre de mots de la référence : WER = erreurs / mots.
fn word_errors(reference: &str, heard: &str) -> (usize, usize) {
    let normalize = |text: &str| -> Vec<String> {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (expected, heard) = (normalize(reference), normalize(heard));
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, want) in expected.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, got) in heard.iter().enumerate() {
            let substitution = diagonal + usize::from(want != got);
            diagonal = row[j + 1];
            row[j + 1] = substitution.min(row[j] + 1).min(diagonal + 1);
        }
    }
    (row[heard.len()], expected.len())
}

#[test]
fn the_word_error_count_is_an_edit_distance_over_words() {
    assert_eq!(word_errors(REFERENCE, "bonjour ceci est un test"), (0, 5));
    assert_eq!(
        word_errors(REFERENCE, "Bonjour, ceci est un texte."),
        (1, 5)
    );
    assert_eq!(word_errors(REFERENCE, "Bonjour ceci est test"), (1, 5));
    assert_eq!(
        word_errors(REFERENCE, "Bonjour, ceci est bien un test"),
        (1, 5)
    );
    assert_eq!(word_errors(REFERENCE, ""), (5, 5));
}
