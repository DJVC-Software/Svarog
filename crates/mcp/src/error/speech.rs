//! La table des codes de [`svarog_speech::Error`] (ADR 0007) : une
//! variante, un code stable en `snake_case`, son message, et ce que le
//! refus nomme en `details`.
//!
//! Les `match` de `code`, de `message` et de `details` n'ont pas de joker :
//! une variante nouvelle ne compile pas sans son code ni sans dire ce
//! qu'elle publie. Le code est le `snake_case` du nom de la variante au
//! moment où la table s'écrit.
//!
//! **Trois codes portent le nom du domaine devant.** Un code est unique sur
//! tout le serveur, tous domaines confondus, et la table écrite en second
//! qualifie la sienne (ADR 0007) : `timeline` avait déjà `text_too_long`,
//! `media` déjà `timeout`, l'adaptateur déjà `response_too_large`. Les
//! trois variantes homonymes d'ici s'écrivent `speech_text_too_long`,
//! `speech_timeout` et `speech_response_too_large` — le nom du domaine
//! devant, comme `media` et `render` l'ont fait, et non `synthesis_` que
//! l'ADR donnait en exemple avant que la règle ne se fixe.
//!
//! **Aucune clé, aucun texte libre dans `details`.** Une clé d'API ne vit
//! dans aucune variante : `MissingCredential` nomme la variable où elle
//! manque, jamais une valeur, et les adaptateurs masquent la clé dans ce
//! que le réseau répète avant que l'erreur ne remonte (`speech::http`).
//! Les champs `detail` — ce que le service, le réseau ou le système ont
//! dit — restent pourtant hors de `details` : un texte libre n'est pas un
//! identifiant que l'agent compare, et c'est le seul endroit par lequel un
//! secret mal masqué sortirait. Le message les porte.
//!
//! **Aucun chemin dans un message.** Sept variantes nomment un fichier du
//! serveur — une synthèse rendue dans le cache, un modèle du magasin, un
//! audio qu'on ajuste ou qu'on transcrit —, hors des racines par
//! construction. Leur message est réécrit sans le chemin ([`message`]),
//! sur le précédent de `media_unwritable` (`error/media.rs`) : l'ADR 0007
//! interdit un chemin absolu hors racines dans un refus.

use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value, json};
use svarog_speech::{Error, ModelSize, Provider};

use super::ToolError;

#[cfg(test)]
mod tests;

/// Ce qui interdit au magasin de télécharger un modèle absent.
const OFFLINE_VARIABLE: &str = "SVAROG_OFFLINE";

/// Ce qui déplace les données de Svarog, et le magasin avec elles.
const DATA_VARIABLE: &str = "SVAROG_DATA_DIR";

/// D'où viennent les modèles du magasin (`speech/models/catalog.rs`).
const MODELS_SOURCE: &str = "https://huggingface.co/ggerganov/whisper.cpp";

impl From<Error> for ToolError {
    fn from(error: Error) -> Self {
        Self {
            code: code(&error),
            message: message(&error),
            details: details(&error),
        }
    }
}

fn code(error: &Error) -> &'static str {
    match error {
        Error::InvalidLanguageTag { .. } => "invalid_language_tag",
        Error::SubtitleSyntax { .. } => "subtitle_syntax",
        Error::WordOutsideSegment { .. } => "word_outside_segment",
        Error::ConfidenceAboveOne { .. } => "confidence_above_one",
        Error::EmptyText => "empty_text",
        Error::TextTooLong { .. } => "speech_text_too_long",
        Error::NotSerbian { .. } => "not_serbian",
        Error::BlankGlossaryField { .. } => "blank_glossary_field",
        Error::PaddedGlossaryField { .. } => "padded_glossary_field",
        Error::DuplicateGlossaryEntry { .. } => "duplicate_glossary_entry",
        Error::MissingCredential { .. } => "missing_credential",
        Error::Unauthorized { .. } => "unauthorized",
        Error::RateLimited { .. } => "rate_limited",
        Error::Timeout { .. } => "speech_timeout",
        Error::Unreachable { .. } => "unreachable",
        Error::ServiceRefused { .. } => "service_refused",
        Error::ResponseTooLarge { .. } => "speech_response_too_large",
        Error::UnexpectedResponse { .. } => "unexpected_response",
        Error::OutputUnwritable { .. } => "output_unwritable",
        Error::ModelMissing { .. } => "model_missing",
        Error::ChecksumMismatch { .. } => "checksum_mismatch",
        Error::ModelRejected { .. } => "model_rejected",
        Error::RedirectRefused { .. } => "redirect_refused",
        Error::ModelDownloadFailed { .. } => "model_download_failed",
        Error::ModelUnreadable { .. } => "model_unreadable",
        Error::AudioUnreadable { .. } => "audio_unreadable",
        Error::TranscriptionFailed { .. } => "transcription_failed",
        Error::RatioOutOfBounds { .. } => "ratio_out_of_bounds",
        Error::FitFailed { .. } => "fit_failed",
        Error::EmptyTranscript => "empty_transcript",
        Error::WordUnplaced { .. } => "word_unplaced",
    }
}

/// Le message du domaine, tel quel — sauf pour les sept variantes qui
/// nomment un fichier du serveur, dont la phrase est reprise sans le
/// chemin. Le `detail` reste : les adaptateurs l'écrivent déjà sans le
/// chemin (`ffmpeg_fit/produce.rs` le vérifie pour ffmpeg). Un audio
/// illisible l'est à l'ajustement comme à la transcription par whisper
/// (SV-096) : la phrase ne dit pas lequel, le `detail` le dit.
fn message(error: &Error) -> String {
    match error {
        Error::OutputUnwritable { detail, .. } => unwritable(detail),
        Error::ModelMissing { size, path } => missing(*size, path),
        Error::ModelRejected {
            size,
            expected,
            found,
            ..
        } => rejected(*size, expected, found),
        Error::ModelUnreadable { detail, .. } => format!("lire un modèle : {detail}"),
        Error::AudioUnreadable { detail, .. } => format!("lire l'audio : {detail}"),
        Error::TranscriptionFailed { detail, .. } => format!("transcrire l'audio : {detail}"),
        Error::FitFailed { detail, .. } => format!("ajuster l'audio : {detail}"),
        Error::InvalidLanguageTag { .. }
        | Error::SubtitleSyntax { .. }
        | Error::WordOutsideSegment { .. }
        | Error::ConfidenceAboveOne { .. }
        | Error::EmptyText
        | Error::TextTooLong { .. }
        | Error::NotSerbian { .. }
        | Error::BlankGlossaryField { .. }
        | Error::PaddedGlossaryField { .. }
        | Error::DuplicateGlossaryEntry { .. }
        | Error::MissingCredential { .. }
        | Error::Unauthorized { .. }
        | Error::RateLimited { .. }
        | Error::Timeout { .. }
        | Error::Unreachable { .. }
        | Error::ServiceRefused { .. }
        | Error::ResponseTooLarge { .. }
        | Error::UnexpectedResponse { .. }
        | Error::ChecksumMismatch { .. }
        | Error::RedirectRefused { .. }
        | Error::ModelDownloadFailed { .. }
        | Error::RatioOutOfBounds { .. }
        | Error::EmptyTranscript
        | Error::WordUnplaced { .. } => error.to_string(),
    }
}

/// Le message d'une écriture refusée, sans le chemin du cache.
fn unwritable(detail: &str) -> String {
    format!("écrire un fichier du moteur de parole : {detail}")
}

/// Le message d'un modèle absent, et comment l'obtenir (SV-451) : son nom
/// de fichier, pas le chemin du magasin.
fn missing(size: ModelSize, path: &Path) -> String {
    let file = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    format!(
        "modèle {size:?} absent du magasin : le serveur le télécharge une fois quand il n'est pas \
         hors ligne — relancer sans {OFFLINE_VARIABLE}=1 —, ou poser {file} \
         ({MODELS_SOURCE}) dans le dossier models des données de Svarog ({DATA_VARIABLE})"
    )
}

/// Le message d'un modèle refusé, sans le chemin du magasin.
fn rejected(size: ModelSize, expected: &str, found: &str) -> String {
    format!(
        "modèle {size:?} : le fichier en place a la somme SHA-256 {found}, attendu {expected} ; laissé en place, à retirer à la main"
    )
}

/// Ce que la variante nomme et que l'agent compare ou recopie : les
/// bornes d'un texte trop long, le service qui a répondu, la variable où
/// une clé manque, un statut HTTP, une ligne ou une entrée à corriger.
///
/// `null` partout où le message dit tout : un temps (aucun n'entre dans
/// `details`, sur le précédent de `error/timeline.rs`), une étiquette ou
/// un texte reçus, un chemin, un `detail` (voir l'en-tête).
fn details(error: &Error) -> Option<Value> {
    match error {
        Error::InvalidLanguageTag { .. }
        | Error::WordOutsideSegment { .. }
        | Error::ConfidenceAboveOne { .. }
        | Error::EmptyText
        | Error::NotSerbian { .. }
        | Error::DuplicateGlossaryEntry { .. }
        | Error::OutputUnwritable { .. }
        | Error::ModelMissing { .. }
        | Error::ChecksumMismatch { .. }
        | Error::ModelRejected { .. }
        | Error::RedirectRefused { .. }
        | Error::ModelDownloadFailed { .. }
        | Error::ModelUnreadable { .. }
        | Error::AudioUnreadable { .. }
        | Error::TranscriptionFailed { .. }
        | Error::RatioOutOfBounds { .. }
        | Error::FitFailed { .. }
        | Error::EmptyTranscript
        | Error::WordUnplaced { .. } => None,
        Error::SubtitleSyntax { line, .. } => Some(json!({ "line": line })),
        Error::TextTooLong { len, max } => Some(json!({ "len": len, "max": max })),
        Error::BlankGlossaryField { index, field }
        | Error::PaddedGlossaryField { index, field } => Some(entry(*index, field)),
        Error::MissingCredential { provider, variable } => {
            Some(from(provider, "variable", variable))
        }
        Error::RateLimited { provider, attempts } => Some(from(provider, "attempts", attempts)),
        Error::ServiceRefused {
            provider, status, ..
        } => Some(from(provider, "status", status)),
        Error::ResponseTooLarge { provider, max } => Some(from(provider, "max", max)),
        Error::Unauthorized { provider }
        | Error::Timeout { provider, .. }
        | Error::Unreachable { provider, .. }
        | Error::UnexpectedResponse { provider, .. } => Some(alone(provider)),
    }
}

/// L'entrée du glossaire à corriger : son rang, et le champ fautif.
fn entry(index: usize, field: &str) -> Value {
    json!({ "index": index, "field": field })
}

/// Le service qui a répondu, et rien d'autre.
fn alone(provider: &Provider) -> Value {
    json!({ "provider": provider_name(provider) })
}

/// Le service qui a répondu, et ce qu'il nomme d'autre sous `key`.
fn from(provider: &Provider, key: &str, value: impl Serialize) -> Value {
    let mut fields = Map::new();
    fields.insert("provider".to_owned(), json!(provider_name(provider)));
    fields.insert(key.to_owned(), json!(value));
    Value::Object(fields)
}

/// Le service, tel que `details.provider` le publie : le `snake_case` du
/// nom de la valeur, comme un code l'est de celui d'une variante.
///
/// `Other` porte le nom qu'un moteur inconnu du dépôt se donne, texte libre
/// qui ne sort pas : la valeur publiée dit seulement que ce n'est aucun des
/// trois.
pub(crate) const fn provider_name(provider: &Provider) -> &'static str {
    match provider {
        Provider::ElevenLabs => "eleven_labs",
        Provider::GoogleTts => "google_tts",
        Provider::Piper => "piper",
        Provider::Other(_) => "other",
    }
}
