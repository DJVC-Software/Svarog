//! La langue qu'on demande à whisper, et celle qu'il rend.
//!
//! whisper ne connaît que des langues ISO 639, `fr` ou `haw`, sans
//! écriture ni région : une étiquette `sr-Latn` lui est demandée en `sr`.
//! Une langue qu'il ne connaît pas est refusée ici, avant de charger le
//! modèle : whisper.cpp 1.8.3 ne la refuse pas, il met le rang `-1` dans
//! son invite et transcrit quand même. Sans langue demandée, il la détecte sur la première fenêtre
//! de l'audio, et c'est son code, relu en [`LanguageTag`], que la
//! transcription porte.

use std::ffi::c_int;
use std::path::Path;

use crate::error::Error;
use crate::language::LanguageTag;

/// Ce qu'on passe à whisper : la langue de `language`, ou `None` pour
/// qu'il la détecte.
///
/// # Errors
///
/// [`Error::TranscriptionFailed`] si whisper ne connaît pas la langue.
pub(super) fn requested<'a>(
    language: Option<&'a LanguageTag>,
    audio: &Path,
) -> Result<Option<&'a str>, Error> {
    let Some(tag) = language else {
        return Ok(None);
    };
    match whisper_rs::get_lang_id(tag.language()) {
        Some(_) => Ok(Some(tag.language())),
        None => Err(failed(
            audio,
            format!("langue « {} » inconnue de whisper", tag.language()),
        )),
    }
}

/// L'étiquette de la langue que whisper a détectée, d'après son rang.
///
/// # Errors
///
/// [`Error::TranscriptionFailed`] si le rang n'est pas celui d'une langue,
/// ou si son code n'est pas une étiquette.
pub(super) fn detected(id: c_int, audio: &Path) -> Result<LanguageTag, Error> {
    let code = whisper_rs::get_lang_str(id)
        .ok_or_else(|| failed(audio, format!("langue détectée inconnue, rang {id}")))?;
    LanguageTag::parse(code).map_err(|error| failed(audio, error.to_string()))
}

fn failed(audio: &Path, detail: String) -> Error {
    Error::TranscriptionFailed {
        path: audio.to_path_buf(),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn no_language_asks_whisper_to_detect_it() -> TestResult {
        assert_eq!(requested(None, Path::new("voix.wav"))?, None);
        Ok(())
    }

    #[test]
    fn a_tag_is_asked_by_its_language_alone() -> TestResult {
        for (text, asked) in [
            ("fr", "fr"),
            ("sr-Latn", "sr"),
            ("sr-Cyrl-RS", "sr"),
            ("en-US", "en"),
        ] {
            let tag = LanguageTag::parse(text)?;
            assert_eq!(requested(Some(&tag), Path::new("voix.wav"))?, Some(asked));
        }
        Ok(())
    }

    #[test]
    fn a_language_whisper_does_not_know_is_refused_by_name() -> TestResult {
        let tag = LanguageTag::parse("tlh")?;
        assert_eq!(
            requested(Some(&tag), Path::new("voix.wav")),
            Err(Error::TranscriptionFailed {
                path: "voix.wav".into(),
                detail: "langue « tlh » inconnue de whisper".to_owned(),
            })
        );
        Ok(())
    }

    #[test]
    fn a_detected_rank_becomes_the_tag_of_its_language() -> TestResult {
        // Les rangs lus dans la table `g_lang` de whisper.cpp 1.8.3
        // (`src/whisper.cpp`, sources de whisper-rs-sys 0.15.0).
        for (id, tag) in [(0, "en"), (6, "fr"), (44, "sr"), (93, "haw")] {
            assert_eq!(
                detected(id, Path::new("voix.wav"))?.as_str(),
                tag,
                "rang {id}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_rank_outside_the_table_is_refused() {
        for id in [-1, 10_000] {
            assert!(
                matches!(
                    detected(id, Path::new("voix.wav")),
                    Err(Error::TranscriptionFailed { detail, .. }) if detail.contains(&id.to_string())
                ),
                "rang {id}"
            );
        }
    }
}
