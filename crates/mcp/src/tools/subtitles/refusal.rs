//! Les refus des sous-titres : un texte trop lourd pour être relu, une
//! langue à laquelle rien n'est attaché, une piste dont le fichier ne se
//! lit plus.

use crate::error::adapter::{SUBTITLES_TOO_LARGE, UNKNOWN_SUBTITLES, UNREADABLE_SUBTITLES};
use crate::error::{ToolError, tool_error};

use super::{MAX_RESPONSE_BYTES, report};

/// Refuse un texte dont la réponse de `subtitles_get` ne tiendrait pas.
///
/// Mesuré sur la réponse elle-même, langue, mode, style et échappement
/// JSON compris : c'est la seule borne qui dise la même chose des deux
/// côtés. `parameter` nomme le champ que l'agent a écrit, `srt` ou `path`.
///
/// # Errors
///
/// `subtitles_too_large` au-delà du plafond de l'ADR 0007.
pub(super) fn fits(
    language: &svarog_project::LanguageTag,
    track: &svarog_project::SubtitleTrack,
    srt: &str,
    parameter: &'static str,
) -> Result<(), ToolError> {
    let bytes = report::size(language, track, srt);
    if bytes > MAX_RESPONSE_BYTES {
        return Err(too_large(bytes as u64, parameter));
    }
    Ok(())
}

/// Le refus d'un texte que `subtitles_get` ne pourrait pas rendre.
pub(super) fn too_large(bytes: u64, parameter: &'static str) -> ToolError {
    tool_error(
        SUBTITLES_TOO_LARGE,
        format!("sous-titres de {bytes} octets, au plus {MAX_RESPONSE_BYTES}"),
    )
    .with_details(serde_json::json!({ "parameter": parameter }))
}

/// Le refus d'une langue bien formée à laquelle rien n'est attaché.
///
/// Partagé avec `render_start`, qui nomme une piste par sa langue lui
/// aussi : deux messages pour un même état apprendraient à l'agent que
/// « inconnu » veut dire deux choses selon l'outil qui le dit. `parameter`
/// est en revanche celui de l'appelant — `language` ici,
/// `subtitle_language` chez `render_start` —, sans quoi l'agent corrigerait
/// un champ que le schéma de son outil n'a pas.
pub(crate) fn unknown_subtitles(
    language: &svarog_project::LanguageTag,
    parameter: &'static str,
) -> ToolError {
    tool_error(
        UNKNOWN_SUBTITLES,
        format!("aucun sous-titre attaché à la langue « {language} »"),
    )
    .with_details(serde_json::json!({
        "language": language.as_str(),
        "parameter": parameter,
    }))
}

/// Le refus d'une piste attachée dont le fichier ne se lit plus.
///
/// Le refus du domaine nommerait le chemin — son message est
/// `lire {path} : {source}` —, et ce chemin est justement celui que toute
/// la conception cache à l'agent : celui du projet et de son répertoire
/// frère. La langue suffit à dire quoi corriger, et c'est tout ce qui
/// sort. Les autres refus du service passent tels quels : aucun ne nomme
/// ce chemin-là.
pub(super) fn unreadable_subtitles(
    language: &svarog_project::LanguageTag,
    refusal: svarog_project::Error,
) -> ToolError {
    match refusal {
        svarog_project::Error::Unreadable { .. } => tool_error(
            UNREADABLE_SUBTITLES,
            format!("les sous-titres attachés à la langue « {language} » ne se lisent plus"),
        )
        .with_details(serde_json::json!({
            "language": language.as_str(),
            "parameter": "language",
        })),
        other => ToolError::from(other),
    }
}
