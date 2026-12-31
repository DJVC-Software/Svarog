//! La table des codes de [`svarog_render::Error`] (ADR 0007) : une
//! variante, un code stable en `snake_case`, son message tel quel, et ce
//! que le refus nomme en `details`.
//!
//! Les `match` de `code` et de `details` n'ont pas de joker : une variante
//! nouvelle ne compile pas sans son code ni sans ses détails. Le code est
//! le `snake_case` du nom de la variante au moment où la table s'écrit.
//!
//! **Trois codes portent le nom du domaine devant.** Un code est unique
//! sur tout le serveur, tous domaines confondus, et la table écrite en
//! second qualifie la sienne (ADR 0007) : `media` avait déjà `unsupported`
//! et `frame_size`, `timeline` déjà `unknown_media`. Les trois variantes
//! homonymes d'ici s'écrivent donc `render_unsupported`,
//! `render_unknown_media` et `render_frame_size`, et elles seules.
//!
//! **Ce que `details` ne publie pas.** Une valeur ne se publie que si un
//! `match` sans joker la tient : les quinze valeurs des quatre
//! énumérations auxiliaires sont dans `values.rs`, le garde-fou que
//! SV-260 disait manquant. Restent dehors l'`io::ErrorKind` d'un refus du
//! système — `#[non_exhaustive]`, donc inmatchable sans joker —,
//! l'`Operation` d'un débordement — huit variantes d'un autre domaine, qui
//! feraient une seconde table de `timeline` —, le codec et le conteneur
//! d'un muxage refusé — deux énumérations imbriquées qu'aucune liste ne
//! tient — et la forme de plateforme d'un `ExitStatus`, dont seul `code()`
//! sort. Leurs messages les portent déjà.
//!
//! **Aucun temps n'entre dans `details`**, sur le précédent de
//! `error/timeline.rs` : `EmptyRange`, `Precision` et `Overflow` n'y
//! mettent rien non plus, et le message dit l'intervalle et la durée.
//! Seule une vitesse en sort, qui n'est pas un temps mais un rapport, et
//! que l'ADR écrit `"num/den"` et rien d'autre.

use serde_json::{Value, json};
use svarog_render::Error;

use super::{ToolError, text};

mod values;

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
        Error::RangeOutsideTimeline { .. } => "range_outside_timeline",
        Error::RangeOffFrame { .. } => "range_off_frame",
        Error::EmptyOutputPath => "empty_output_path",
        Error::PresentedMediaIndex => "presented_media_index",
        Error::FrameMismatch { .. } => "frame_mismatch",
        Error::CrfOutOfRange { .. } => "crf_out_of_range",
        Error::IncompatibleContainer { .. } => "incompatible_container",
        Error::PercentOutOfRange { .. } => "percent_out_of_range",
        Error::EmptyGraph => "empty_graph",
        Error::UnproducedOutput { .. } => "unproduced_output",
        Error::Unsupported { .. } => "render_unsupported",
        Error::EmptyTimeline => "empty_timeline",
        Error::NoVideoTrack => "no_video_track",
        Error::UnknownMedia { .. } => "render_unknown_media",
        Error::FontNotFound { .. } => "font_not_found",
        Error::SpeedOutOfRange { .. } => "speed_out_of_range",
        Error::TransitionWithoutHandle { .. } => "transition_without_handle",
        Error::TransitionOutsideTimeline { .. } => "transition_outside_timeline",
        Error::TransitionShorterThanAFrame { .. } => "transition_shorter_than_a_frame",
        Error::TimeOverflow { .. } => "time_overflow",
        Error::Srt { .. } => "srt",
        Error::SubtitleFontName => "subtitle_font_name",
        Error::SubtitlePathNotUtf8 => "subtitle_path_not_utf8",
        Error::FrameTooNarrow { .. } => "frame_too_narrow",
        Error::File { .. } => "file",
        Error::Spawn { .. } => "spawn",
        Error::FrameSize { .. } => "render_frame_size",
        Error::Follow { .. } => "follow",
        Error::Ffmpeg { .. } => "ffmpeg",
        Error::Worker { .. } => "worker",
        Error::Cancelled => "cancelled",
    }
}

/// La largeur d'aperçu refusée et le cadre qui la refuse, en trois
/// nombres : l'agent en recalcule la largeur minimale sans relire le
/// message. Un couple `[w, h]` serait un tableau, que l'ADR 0007
/// n'admet pas dans `details`.
fn too_narrow(width: u32, resolution: (u32, u32)) -> Value {
    json!({
        "width": width,
        "frame_width": resolution.0,
        "frame_height": resolution.1,
    })
}

/// Le cadre que le préréglage exige et celui du projet, en quatre
/// nombres, pour la même raison.
fn mismatch(frame: (u32, u32), resolution: (u32, u32)) -> Value {
    json!({
        "frame_width": frame.0,
        "frame_height": frame.1,
        "width": resolution.0,
        "height": resolution.1,
    })
}

/// Ce que la variante nomme, sous les noms de ses champs : les bornes que
/// l'agent compare, les identifiants du projet en chaîne décimale, et les
/// valeurs `snake_case` des énumérations que `values.rs` tient.
///
/// `null` partout où le message dit tout ce qui se publie (voir
/// l'en-tête).
fn details(error: &Error) -> Option<Value> {
    match *error {
        Error::RangeOutsideTimeline { .. }
        | Error::RangeOffFrame { .. }
        | Error::EmptyOutputPath
        | Error::PresentedMediaIndex
        | Error::IncompatibleContainer { .. }
        | Error::EmptyGraph
        | Error::EmptyTimeline
        | Error::NoVideoTrack
        // Les deux refus de fondu nomment des temps, et aucun temps
        // n'entre dans `details` (voir l'en-tête) : leur message dit la
        // coupe, ce qui manque et la trame.
        | Error::TransitionWithoutHandle { .. }
        | Error::TransitionOutsideTimeline { .. }
        | Error::TransitionShorterThanAFrame { .. }
        | Error::TimeOverflow { .. }
        | Error::SubtitleFontName
        | Error::SubtitlePathNotUtf8
        | Error::Spawn { .. }
        | Error::Follow { .. }
        | Error::Worker { .. }
        | Error::Cancelled => None,
        Error::CrfOutOfRange { value } | Error::PercentOutOfRange { value } => {
            Some(json!({ "value": value }))
        }
        Error::UnproducedOutput { output } => Some(json!({ "output": values::output(output) })),
        Error::Unsupported { what } => Some(json!({ "what": values::unsupported(what) })),
        Error::UnknownMedia { id } => Some(json!({ "id": text(id) })),
        Error::FontNotFound { layer } => Some(json!({ "layer": text(layer) })),
        // Une vitesse s'écrit `"num/den"` et rien d'autre (ADR 0007), par
        // la sérialisation du domaine : une seconde grammaire ici
        // finirait par diverger de la sienne. Écrire un `Ratio` n'échoue
        // pas ; `null` dirait ce qu'une vitesse absente dirait.
        Error::SpeedOutOfRange { speed } => {
            Some(json!({ "speed": serde_json::to_value(speed).unwrap_or(Value::Null) }))
        }
        Error::Srt { line, defect } => {
            Some(json!({ "line": line, "defect": values::defect(defect) }))
        }
        Error::File { file, .. } => Some(json!({ "file": values::file(file) })),
        Error::FrameTooNarrow { width, resolution } => Some(too_narrow(width, resolution)),
        Error::FrameMismatch { frame, resolution } => Some(mismatch(frame, resolution)),
        // Deux comptes d'octets, que l'agent compare sans avoir à
        // relire le message.
        Error::FrameSize { expected, found } => {
            Some(json!({ "expected": expected, "found": found }))
        }
        // `code()` est `None` quand un signal a arrêté ffmpeg : l'agent
        // lit alors le message, qui nomme le signal.
        Error::Ffmpeg { status } => Some(json!({ "exit_code": status.code() })),
    }
}
