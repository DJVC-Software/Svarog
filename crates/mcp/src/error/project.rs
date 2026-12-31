//! La table des codes de [`svarog_project::Error`] (ADR 0007) : une
//! variante, un code stable en `snake_case`, son message tel quel, et ce
//! que le refus nomme en `details`.
//!
//! Les `match` de `code` et de `details` n'ont pas de joker : une variante
//! nouvelle ne compile pas sans son code ni sans ses détails. Le code est
//! le `snake_case` du nom de la variante au moment où la table s'écrit ;
//! aucun ne se heurte à ceux de `timeline`, écrits en premier, donc aucun
//! n'est qualifié.
//!
//! **Aucun chemin n'entre dans `details`**, et un test le tient : ce que
//! les variantes de ce domaine nomment, ce sont des fichiers, et la forme
//! relative de l'ADR 0007 n'est pas livrée (docs/INGENIERIE.md § 7). Le
//! `message`, lui, est celui du domaine, inchangé : pour les quatre outils
//! de SV-141, le fichier qu'il nomme est celui que l'agent a donné, et
//! depuis SV-164 ce fichier est sous une racine déclarée — l'ADR 0007
//! n'interdit dans un `message` que le chemin absolu **hors** racines. Les
//! frères que le service dérive — `.lock`, `.tmp`, `.bak`,
//! `.autosave.svarog` — le sont avec lui.

use serde_json::{Value, json};
use svarog_project::Error;

use super::{ToolError, text};

#[cfg(test)]
mod tests;

impl From<Error> for ToolError {
    fn from(error: Error) -> Self {
        Self {
            code: code(&error),
            message: error.to_string(),
            details: details(&error),
        }
    }
}

fn code(error: &Error) -> &'static str {
    match error {
        Error::Unreadable { .. } => "unreadable",
        Error::Unwritable { .. } => "unwritable",
        Error::Unremovable { .. } => "unremovable",
        Error::Locked { .. } => "locked",
        Error::NoProject => "no_project",
        Error::AlreadyOpen { .. } => "already_open",
        Error::MediaOutsideBounds => "media_outside_bounds",
        Error::InvalidSubtitles { .. } => "invalid_subtitles",
        Error::Command { .. } => "command",
        Error::Media { .. } => "media",
        Error::Json { .. } => "json",
        Error::NotAnObject => "not_an_object",
        Error::SchemaBeforeFirst { .. } => "schema_before_first",
        Error::SchemaTooNew { .. } => "schema_too_new",
        Error::Migration { .. } => "migration",
        Error::OtioTime { .. } => "otio_time",
        Error::OtioMisplaced { .. } => "otio_misplaced",
        Error::OtioRelativeMedia { .. } => "otio_relative_media",
        Error::OtioMediaPath { .. } => "otio_media_path",
        Error::OtioNotATimeline { .. } => "otio_not_a_timeline",
        Error::OtioSchemaTooNew { .. } => "otio_schema_too_new",
        Error::OtioField { .. } => "otio_field",
        Error::OtioInexactTime { .. } => "otio_inexact_time",
        Error::OtioImportTime { .. } => "otio_import_time",
    }
}

/// Ce que la variante nomme, sous les noms de ses champs : les nombres que
/// l'agent compare — versions de schéma, ligne fautive d'un `.srt` refusé,
/// nombre d'un temps OTIO tel que le fichier l'écrit —, le tenant d'un
/// verrou, les identifiants en chaîne décimale, et le refus enveloppé sous
/// `source`, à la même forme à trois champs (ADR 0007). Un `.srt` refusé
/// n'enveloppe rien : le domaine a déjà mis le lecteur `SubRip` dans ses
/// propres mots (`project/src/error.rs`), et sa phrase est dans le `message`.
///
/// `null` partout où la variante ne nomme qu'un chemin ou qu'un détail du
/// système : le message les porte déjà, et un chemin ne sort pas d'ici.
fn details(error: &Error) -> Option<Value> {
    match error {
        Error::Unreadable { .. }
        | Error::Unwritable { .. }
        | Error::Unremovable { .. }
        | Error::NoProject
        | Error::AlreadyOpen { .. }
        // Rien : ni le média, ni son chemin, ni leur nombre. Ce refus dit
        // qu'un fichier nomme ce qui n'est pas autorisé, et c'est tout —
        // en dire plus ferait de `project_open` une sonde du disque.
        | Error::MediaOutsideBounds
        | Error::Json { .. }
        // Un endroit dans le document n'est ni un nombre ni un identifiant :
        // `details` n'admet pas de chaîne libre (ADR 0007), le message le porte.
        | Error::OtioNotATimeline { .. }
        | Error::OtioField { .. }
        | Error::NotAnObject => None,
        Error::Locked { by_pid, since } => Some(holder(*by_pid, *since)),
        // Le refus du domaine des médias, depuis que sa table existe
        // (SV-142) : l'agent lit `media`, puis le code de ce qui a
        // vraiment refusé, et c'est celui-là qui lui dit quoi corriger.
        Error::Media { source } => Some(json!({ "source": super::media::refusal(source) })),
        // Les deux `at` des refus de temps restent dans le message, comme celui
        // d'`otio_field` et pour la même raison : pas de chaîne libre (ADR 0007).
        Error::Command { source } | Error::OtioTime { source }
        | Error::OtioImportTime { source, .. } => Some(wrapped(source)),
        Error::OtioInexactTime { number, .. } => Some(json!({ "number": number })),
        Error::SchemaBeforeFirst { found } => Some(json!({ "found": found })),
        Error::SchemaTooNew { found, supported }
        | Error::OtioSchemaTooNew {
            found, supported, ..
        } => Some(json!({ "found": found, "supported": supported })),
        Error::Migration { from, to, .. } => Some(json!({ "from": from, "to": to })),
        Error::InvalidSubtitles { line, .. } => Some(json!({ "line": line })),
        Error::OtioMisplaced { track, .. } => Some(json!({ "track": text(*track) })),
        Error::OtioRelativeMedia { id, .. } | Error::OtioMediaPath { id, .. } => {
            Some(json!({ "id": text(*id) }))
        }
    }
}

/// Le tenant du verrou, tel que son fichier le déclare : deux chaînes, ou
/// `null` chacune quand la déclaration manque — le refus tient sans elle,
/// c'est l'OS qui l'a prononcé.
fn holder(by_pid: Option<u32>, since: Option<u64>) -> Value {
    json!({
        "by_pid": by_pid.map(|pid| pid.to_string()),
        "since": since.map(|seconds| seconds.to_string()),
    })
}

/// Le refus du domaine du temps, enveloppé sous `source` à la même forme à
/// trois champs, comme `link_failed` de `timeline`.
fn wrapped(source: &svarog_timeline::Error) -> Value {
    json!({ "source": ToolError::from(source.clone()) })
}
