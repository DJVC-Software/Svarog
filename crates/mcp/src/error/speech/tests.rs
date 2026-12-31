//! Chaque variante de [`Error`] passée par la table (`fixtures::errors`) :
//! un code non vide en `snake_case`, unique sur tout le serveur, le
//! message tel quel hors des sept qui nomment un fichier du serveur ; ce
//! que `details` a le droit de porter ; et, en clair, ce que l'agent lit
//! des refus que les outils de parole rendront d'abord.

use std::collections::BTreeSet;
use std::error::Error as StdError;

use serde_json::json;
use svarog_media::fixtures as media_fixtures;
use svarog_project::fixtures as project_fixtures;
use svarog_render::fixtures as render_fixtures;
use svarog_speech::fixtures;
use svarog_timeline::fixtures as timeline_fixtures;

use super::*;
use crate::error::adapter::CODES;
use crate::testing::is_snake_case;

mod secrecy;

type TestResult = Result<(), Box<dyn StdError>>;

/// Combien de variantes la table porte. Le littéral est le garde-fou : le
/// dériver de ce que le code sous test lit ne garderait rien.
const VARIANTS: usize = 31;

/// Les codes promis à l'agent, par rang de variante ([`rank`]), écrits à
/// la main : « un code ne se renomme pas » (ADR 0007), et seul un littéral
/// hors de la table voit un renommage. La forme, l'unicité et le préfixe,
/// que les autres épreuves jugent, laissent passer `rate_limit` pour
/// `rate_limited`.
const PROMISED: [&str; VARIANTS] = [
    "invalid_language_tag",
    "subtitle_syntax",
    "word_outside_segment",
    "confidence_above_one",
    "empty_text",
    "speech_text_too_long",
    "not_serbian",
    "blank_glossary_field",
    "padded_glossary_field",
    "duplicate_glossary_entry",
    "missing_credential",
    "unauthorized",
    "rate_limited",
    "speech_timeout",
    "unreachable",
    "service_refused",
    "speech_response_too_large",
    "unexpected_response",
    "output_unwritable",
    "model_missing",
    "checksum_mismatch",
    "model_rejected",
    "redirect_refused",
    "model_download_failed",
    "model_unreadable",
    "audio_unreadable",
    "transcription_failed",
    "ratio_out_of_bounds",
    "fit_failed",
    "empty_transcript",
    "word_unplaced",
];

/// Le rang d'une variante dans la table, par un `match` sans joker.
///
/// Ce que le compilateur tient, c'est que `code`, `message` et `details`
/// traitent chaque variante ; ce qu'il ne tient pas, c'est que
/// `fixtures::errors` en porte une. Sans ce rang, une variante nouvelle
/// traverserait la suite sans y entrer.
fn rank(error: &Error) -> usize {
    match error {
        Error::InvalidLanguageTag { .. } => 0,
        Error::SubtitleSyntax { .. } => 1,
        Error::WordOutsideSegment { .. } => 2,
        Error::ConfidenceAboveOne { .. } => 3,
        Error::EmptyText => 4,
        Error::TextTooLong { .. } => 5,
        Error::NotSerbian { .. } => 6,
        Error::BlankGlossaryField { .. } => 7,
        Error::PaddedGlossaryField { .. } => 8,
        Error::DuplicateGlossaryEntry { .. } => 9,
        Error::MissingCredential { .. } => 10,
        Error::Unauthorized { .. } => 11,
        Error::RateLimited { .. } => 12,
        Error::Timeout { .. } => 13,
        Error::Unreachable { .. } => 14,
        Error::ServiceRefused { .. } => 15,
        Error::ResponseTooLarge { .. } => 16,
        Error::UnexpectedResponse { .. } => 17,
        Error::OutputUnwritable { .. } => 18,
        Error::ModelMissing { .. } => 19,
        Error::ChecksumMismatch { .. } => 20,
        Error::ModelRejected { .. } => 21,
        Error::RedirectRefused { .. } => 22,
        Error::ModelDownloadFailed { .. } => 23,
        Error::ModelUnreadable { .. } => 24,
        Error::AudioUnreadable { .. } => 25,
        Error::TranscriptionFailed { .. } => 26,
        Error::RatioOutOfBounds { .. } => 27,
        Error::FitFailed { .. } => 28,
        Error::EmptyTranscript => 29,
        Error::WordUnplaced { .. } => 30,
    }
}

/// Les codes écrits avant cette table : les quatre autres domaines et
/// l'adaptateur.
fn written_first() -> Result<BTreeSet<&'static str>, Box<dyn StdError>> {
    let mut codes: BTreeSet<&'static str> = CODES.into_iter().collect();
    for error in timeline_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in project_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in media_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    for error in render_fixtures::errors()? {
        codes.insert(ToolError::from(error).code);
    }
    Ok(codes)
}

#[test]
fn the_samples_carry_every_variant_exactly_once() -> TestResult {
    let ranks: Vec<usize> = fixtures::errors()?.iter().map(rank).collect();
    let distinct: BTreeSet<usize> = ranks.iter().copied().collect();
    assert_eq!(ranks.len(), VARIANTS, "{ranks:?}");
    let expected: BTreeSet<usize> = (0..VARIANTS).collect();
    assert_eq!(
        distinct, expected,
        "une variante en double ou absente : {ranks:?}"
    );
    Ok(())
}

/// Un exemplaire par variante, donc un code par exemplaire. Le message est
/// celui du domaine, sauf pour les sept variantes qui nomment un fichier du
/// serveur, que ce `matches!` liste à la main : le `match` de la table ne
/// peut pas servir d'oracle à lui-même.
#[test]
fn every_variant_has_its_own_snake_case_code_and_keeps_its_message() -> TestResult {
    let mut codes = BTreeSet::new();
    for error in fixtures::errors()? {
        let rewritten = matches!(
            error,
            Error::OutputUnwritable { .. }
                | Error::ModelMissing { .. }
                | Error::ModelRejected { .. }
                | Error::ModelUnreadable { .. }
                | Error::AudioUnreadable { .. }
                | Error::TranscriptionFailed { .. }
                | Error::FitFailed { .. }
        );
        let message = error.to_string();
        let refusal = ToolError::from(error);
        assert!(is_snake_case(refusal.code), "code « {} »", refusal.code);
        if rewritten {
            assert_ne!(refusal.message, message, "« {} »", refusal.code);
        } else {
            assert_eq!(refusal.message, message, "« {} »", refusal.code);
        }
        assert!(codes.insert(refusal.code), "« {} » déjà pris", refusal.code);
    }
    Ok(())
}

/// Chaque variante rend le code qui lui a été promis, et aucun autre.
#[test]
fn every_variant_keeps_the_code_it_was_promised() -> TestResult {
    for error in fixtures::errors()? {
        let promised = PROMISED.get(rank(&error)).copied();
        let code = ToolError::from(error).code;
        assert_eq!(Some(code), promised, "« {code} » renommé");
    }
    Ok(())
}

/// Un code est unique sur tout le serveur, tous domaines confondus
/// (ADR 0007).
#[test]
fn no_code_is_shared_with_the_tables_written_first() -> TestResult {
    let taken = written_first()?;
    // Une boucle sur une liste vide n'affirme rien.
    assert!(!taken.is_empty());
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        assert!(!taken.contains(code), "« {code} » déjà pris avant");
    }
    Ok(())
}

/// Seules les variantes dont une table écrite avant porte déjà le nom
/// s'écrivent avec leur domaine devant.
#[test]
fn only_the_variants_named_by_an_earlier_table_carry_their_domain() -> TestResult {
    let taken = written_first()?;
    let mut qualified = BTreeSet::new();
    for error in fixtures::errors()? {
        let code = ToolError::from(error).code;
        match code.strip_prefix("speech_") {
            Some(bare) => {
                assert!(taken.contains(bare), "« {code} » sans homonyme avant");
                qualified.insert(code);
            }
            None => assert!(!taken.contains(&*format!("speech_{code}"))),
        }
    }
    let expected = BTreeSet::from([
        "speech_response_too_large",
        "speech_text_too_long",
        "speech_timeout",
    ]);
    assert_eq!(qualified, expected);
    Ok(())
}

/// Les refus que `speech_synthesize` et `speech_voices` rendront d'abord,
/// écrits en clair : le code et ce que l'agent lit pour corriger.
#[test]
fn what_the_agent_reads_first_is_written_in_full() {
    let missing = ToolError::from(Error::MissingCredential {
        provider: Provider::ElevenLabs,
        variable: "ELEVENLABS_API_KEY",
    });
    assert_eq!(missing.code, "missing_credential");
    assert_eq!(
        missing.details,
        Some(json!({ "provider": "eleven_labs", "variable": "ELEVENLABS_API_KEY" }))
    );
    let long = ToolError::from(Error::TextTooLong {
        len: 5_001,
        max: 5_000,
    });
    assert_eq!(long.code, "speech_text_too_long");
    assert_eq!(long.details, Some(json!({ "len": 5_001, "max": 5_000 })));
    let refused = ToolError::from(Error::ServiceRefused {
        provider: Provider::GoogleTts,
        status: 404,
        detail: "voice not found".to_owned(),
    });
    assert_eq!(refused.code, "service_refused");
    assert_eq!(
        refused.details,
        Some(json!({ "provider": "google_tts", "status": 404 }))
    );
    assert_eq!(ToolError::from(Error::EmptyText).details, None);
}

/// Les quatre valeurs de `details.provider`, en clair : un `match` sans
/// joker tient qu'une valeur nouvelle soit nommée, pas qu'elle garde le
/// nom que l'agent lit.
#[test]
fn the_four_provider_values_keep_the_names_the_agent_reads() {
    assert_eq!(provider_name(&Provider::ElevenLabs), "eleven_labs");
    assert_eq!(provider_name(&Provider::GoogleTts), "google_tts");
    assert_eq!(provider_name(&Provider::Piper), "piper");
    assert_eq!(provider_name(&Provider::Other("azure".to_owned())), "other");
}

/// Un modèle absent dit comment l'obtenir (SV-451) : son fichier, d'où il
/// vient, et la variable qui empêche le serveur de le télécharger, dans
/// le message — sans le chemin du magasin.
#[test]
fn a_missing_model_says_how_to_get_it() {
    let store = std::env::temp_dir().join("magasin-du-serveur");
    let refusal = ToolError::from(Error::ModelMissing {
        size: ModelSize::Base,
        path: store.join("ggml-base.bin"),
    });
    assert_eq!(refusal.code, "model_missing");
    for said in ["ggml-base.bin", "huggingface.co", "SVAROG_OFFLINE"] {
        assert!(refusal.message.contains(said), "{}", refusal.message);
    }
    assert!(
        !refusal.message.contains("magasin-du-serveur"),
        "{}",
        refusal.message
    );
}
