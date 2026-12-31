//! Un exemplaire de chaque variante d'[`Error`] : ce sur quoi la table des
//! codes du serveur MCP (ADR 0007) se prouve exhaustive.
//!
//! Derrière la feature `fixtures`, ou en test du crate : du code de test
//! dans la bibliothèque, compilé sur demande seulement, sur le patron de
//! `svarog_media::fixtures`. Une variante nouvelle prend son exemplaire
//! ici, dans la liste de sa famille.
//!
//! La liste est bâtie par concaténation, donc rien dans ce fichier ne dit
//! qu'elle est complète : ce qui le dit est un `match` sans joker côté
//! serveur, `rank` de `mcp/src/error/speech/tests.rs`, avec le décompte
//! des variantes en littéral.
//!
//! Aucun chemin d'exemplaire n'est absolu, et aucun ne porte de clé :
//! le message d'un refus se lit dans un test, et ni la machine qui l'a
//! écrit ni un secret n'ont à y entrer.

use std::path::PathBuf;
use std::time::Duration;

use svarog_timeline::{Error as TimelineError, Ratio, TimeRange, Timecode};

use crate::error::Error;
use crate::port::ModelSize;
use crate::voice::Provider;

/// Un exemplaire de chaque variante d'[`Error`], par famille : les règles
/// des valeurs du domaine, ce qu'un service distant répond, ce que le
/// magasin de modèles refuse, ce que l'ajustement de durée rapporte, ce que
/// la transcription et l'alignement rapportent.
///
/// # Errors
///
/// Celle du domaine du temps : les exemplaires qui nomment un intervalle,
/// une durée ou un rapport les tirent par les écritures du domaine au lieu
/// de les contourner.
pub fn errors() -> Result<Vec<Error>, TimelineError> {
    let mut samples = rule_samples()?;
    samples.extend(glossary_samples());
    samples.extend(service_samples());
    samples.extend(model_samples());
    samples.extend(fit_samples()?);
    samples.extend(transcription_samples());
    Ok(samples)
}

/// Ce que les valeurs du domaine refusent : une étiquette, un sous-titre
/// relu, un mot hors de son segment, une confiance, un texte à dire.
fn rule_samples() -> Result<Vec<Error>, TimelineError> {
    Ok(vec![
        Error::InvalidLanguageTag {
            text: "xx-YY-zz".to_owned(),
        },
        Error::SubtitleSyntax {
            line: 7,
            reason: "horodatage attendu".to_owned(),
        },
        Error::WordOutsideSegment {
            text: "dan".to_owned(),
            word: TimeRange::new(Timecode::new(5, 1)?, Timecode::new(1, 2)?)?,
            segment: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(4, 1)?)?,
        },
        Error::ConfidenceAboveOne {
            value: Ratio::new(3, 2)?,
        },
        Error::EmptyText,
        Error::TextTooLong {
            len: 5_001,
            max: 5_000,
        },
        Error::NotSerbian {
            language: "fr".to_owned(),
        },
    ])
}

/// Ce que le glossaire du projet refuse.
fn glossary_samples() -> Vec<Error> {
    vec![
        Error::BlankGlossaryField {
            index: 2,
            field: "target",
        },
        Error::PaddedGlossaryField {
            index: 3,
            field: "source",
        },
        Error::DuplicateGlossaryEntry {
            term: "Svarog".to_owned(),
        },
    ]
}

/// Ce qu'un service distant répond, ou ce qui manque pour lui parler.
fn service_samples() -> Vec<Error> {
    vec![
        Error::MissingCredential {
            provider: Provider::ElevenLabs,
            variable: "ELEVENLABS_API_KEY",
        },
        Error::Unauthorized {
            provider: Provider::ElevenLabs,
        },
        Error::RateLimited {
            provider: Provider::GoogleTts,
            attempts: 3,
        },
        Error::Timeout {
            provider: Provider::ElevenLabs,
            timeout: Duration::from_secs(60),
        },
        Error::Unreachable {
            provider: Provider::GoogleTts,
            detail: "connexion refusée".to_owned(),
        },
        Error::ServiceRefused {
            provider: Provider::ElevenLabs,
            status: 422,
            detail: "voix inconnue".to_owned(),
        },
        Error::ResponseTooLarge {
            provider: Provider::ElevenLabs,
            max: 52_428_800,
        },
        Error::UnexpectedResponse {
            provider: Provider::GoogleTts,
            detail: "audioContent absent".to_owned(),
        },
    ]
}

/// Ce que le magasin de modèles et l'écriture d'un fichier refusent.
fn model_samples() -> Vec<Error> {
    vec![
        Error::OutputUnwritable {
            path: PathBuf::from("synth/0001.mp3"),
            detail: "disque plein".to_owned(),
        },
        Error::ModelMissing {
            size: ModelSize::Small,
            path: PathBuf::from("models/ggml-small.bin"),
        },
        Error::ChecksumMismatch {
            size: ModelSize::Base,
            expected: "aa".repeat(32),
            found: "bb".repeat(32),
        },
        Error::ModelRejected {
            size: ModelSize::Tiny,
            path: PathBuf::from("models/ggml-tiny.bin"),
            expected: "cc".repeat(32),
            found: "dd".repeat(32),
        },
        Error::RedirectRefused {
            host: "example.invalid".to_owned(),
        },
        Error::ModelDownloadFailed {
            size: ModelSize::Medium,
            detail: "taille inattendue".to_owned(),
        },
        Error::ModelUnreadable {
            path: PathBuf::from("models/ggml-large.bin"),
            detail: "accès refusé".to_owned(),
        },
    ]
}

/// Ce que l'ajustement d'une synthèse à son segment rapporte.
fn fit_samples() -> Result<Vec<Error>, TimelineError> {
    Ok(vec![
        Error::AudioUnreadable {
            path: PathBuf::from("synth/0002.wav"),
            detail: "aucun flux audio".to_owned(),
        },
        Error::RatioOutOfBounds {
            measured: Timecode::new(3, 1)?,
            target: Timecode::new(0, 1)?,
        },
        Error::FitFailed {
            path: PathBuf::from("synth/0003.wav"),
            detail: "Invalid data found when processing input".to_owned(),
        },
    ])
}

/// Ce que la transcription par whisper (SV-096) et l'alignement d'un texte
/// sur elle (SV-104) rapportent.
fn transcription_samples() -> Vec<Error> {
    vec![
        Error::TranscriptionFailed {
            path: PathBuf::from("audio/0004.wav"),
            detail: "langue détectée inconnue, rang 99".to_owned(),
        },
        Error::EmptyTranscript,
        Error::WordUnplaced {
            text: "Svarog".to_owned(),
            detail: "addition : résultat hors de l'étendue de Timecode".to_owned(),
        },
    ]
}
