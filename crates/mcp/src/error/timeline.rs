//! La table des codes de [`svarog_timeline::Error`] (ADR 0007) : une
//! variante, un code stable en `snake_case`, son message tel quel, et les
//! identifiants qu'elle nomme en `details`, sous les noms de ses champs.
//!
//! Les `match` de `code` et de `details` n'ont pas de joker : une variante
//! nouvelle ne compile pas sans son code ni sans ses détails. Le code est
//! un contrat avec l'agent : renommer une variante ne le change pas, et un
//! code retiré ne ressert jamais. Quand `code` atteint ses quarante
//! lignes, c'est un sous-enum à découper dans le domaine, comme
//! `LinkError` — un bras ici par sous-enum —, pas un joker à poser.

use serde::Serialize;
use serde_json::{Map, Value, json};
use svarog_timeline::{
    Error, GridError, HistoryError, LayerError, LinkError, NameError, ParseError, TextError,
    TrackId,
};

use super::{ToolError, text};

mod nest;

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
        Error::ZeroDenominator => "zero_denominator",
        Error::ZeroResolution { .. } => "zero_resolution",
        Error::Overflow { .. } => "overflow",
        Error::Overlap { .. } => "overlap",
        Error::EmptyRange { .. } => "empty_range",
        Error::IdsExhausted => "ids_exhausted",
        Error::NegativeRatio { .. } => "negative_ratio",
        Error::ZeroSpeed => "zero_speed",
        Error::DuplicateMarker { .. } => "duplicate_marker",
        Error::PositionOutOfImage { .. } => "position_out_of_image",
        Error::NoCutAt { .. } => "no_cut_at",
        Error::TransitionTooLong { .. } => "transition_too_long",
        Error::FadesTooLong { .. } => "fades_too_long",
        Error::WrongTrackKind { .. } => "wrong_track_kind",
        Error::UnknownTrack { .. } => "unknown_track",
        Error::SelfDuck { .. } => "self_duck",
        Error::DuplicateClip { .. } => "duplicate_clip",
        Error::DuplicateRegion { .. } => "duplicate_region",
        Error::ClipIndexMismatch { .. } => "clip_index_mismatch",
        Error::AtBoundary { .. } => "at_boundary",
        Error::NoClipAt { .. } => "no_clip_at",
        Error::DuplicateTrack { .. } => "duplicate_track",
        Error::TrackLocked { .. } => "track_locked",
        Error::ClipNotOnTrack { .. } => "clip_not_on_track",
        Error::Collision { .. } => "collision",
        Error::SourceExhausted { .. } => "source_exhausted",
        Error::UnknownClip { .. } => "unknown_clip",
        Error::WrongMedia { .. } => "wrong_media",
        Error::NoNeighbour { .. } => "no_neighbour",
        Error::UnknownMedia { .. } => "unknown_media",
        Error::Grid(grid) => grid_code(grid),
        Error::Layer(layer) => layer_code(*layer),
        Error::Link(link) => link_code(link),
        Error::Parse(parse) => parse_code(parse),
        Error::History(history) => history_code(*history),
        Error::Text(text) => text_code(text),
        Error::Name(name) => name_code(name),
        Error::Nest(nest) => nest::code(*nest),
    }
}

fn name_code(name: &NameError) -> &'static str {
    match name {
        NameError::UnknownTrackName { .. } => "unknown_track_name",
        NameError::AmbiguousTrackName { .. } => "ambiguous_track_name",
    }
}

fn text_code(text: &TextError) -> &'static str {
    match text {
        TextError::TooLong { .. } => "text_too_long",
        TextError::ControlChar { .. } => "text_control_char",
        TextError::MotionDuration { .. } => "motion_duration",
    }
}

/// Les trois règles de la grille. `precision` et `zero_frame_rate`
/// gardent la chaîne qu'elles avaient avant d'être portées par
/// `GridError` : un code est un contrat avec l'agent, et le découpage
/// d'`Error` n'en est pas un changement.
fn grid_code(grid: &GridError) -> &'static str {
    match grid {
        GridError::ZeroFrameRate => "zero_frame_rate",
        GridError::Precision { .. } => "precision",
        GridError::OffFrame { .. } => "off_frame",
    }
}

fn layer_code(layer: LayerError) -> &'static str {
    match layer {
        LayerError::LayerOverlap { .. } => "layer_overlap",
        LayerError::UnknownLayer { .. } => "unknown_layer",
    }
}

fn link_code(link: &LinkError) -> &'static str {
    match link {
        LinkError::TooFewMembers { .. } => "too_few_members",
        LinkError::AlreadyLinked { .. } => "already_linked",
        LinkError::NotLinked { .. } => "not_linked",
        LinkError::SameTrackLink { .. } => "same_track_link",
        LinkError::LinkFailed { .. } => "link_failed",
        LinkError::DuplicateLinkGroup { .. } => "duplicate_link_group",
        LinkError::LinkIndexMismatch { .. } => "link_index_mismatch",
    }
}

fn parse_code(parse: &ParseError) -> &'static str {
    match parse {
        ParseError::InvalidColor { .. } => "invalid_color",
        ParseError::InvalidRatio { .. } => "invalid_ratio",
        ParseError::InvalidDecimal { .. } => "invalid_decimal",
    }
}

fn history_code(history: HistoryError) -> &'static str {
    match history {
        HistoryError::NothingToUndo => "nothing_to_undo",
        HistoryError::NothingToRedo => "nothing_to_redo",
    }
}

/// Les identifiants que la variante nomme, sous les noms de ses champs ;
/// rien pour une règle du temps, d'une forme, d'une forme écrite, du
/// contenu d'un calque ou de l'historique, dont le message dit tout.
fn details(error: &Error) -> Option<Value> {
    match *error {
        Error::ZeroDenominator
        | Error::ZeroSpeed
        | Error::IdsExhausted
        | Error::ZeroResolution { .. }
        | Error::Grid(_)
        | Error::Overflow { .. }
        | Error::EmptyRange { .. }
        | Error::NegativeRatio { .. }
        | Error::PositionOutOfImage { .. }
        | Error::TransitionTooLong { .. }
        | Error::Parse(_)
        | Error::History(_)
        | Error::Text(_) => None,
        Error::Overlap { track, a, b } => Some(overlap(track, a, b)),
        Error::Layer(layer) => Some(layer_details(layer)),
        Error::DuplicateMarker { id } => Some(one("id", id)),
        Error::DuplicateRegion { id } => Some(one("id", id)),
        Error::DuplicateClip { id } => Some(one("id", id)),
        Error::DuplicateTrack { id } => Some(one("id", id)),
        Error::NoCutAt { track, .. }
        | Error::NoClipAt { track, .. }
        | Error::UnknownTrack { track }
        | Error::SelfDuck { track }
        | Error::TrackLocked { track }
        | Error::WrongTrackKind { track, .. } => Some(one("track", track)),
        Error::ClipIndexMismatch { clip }
        | Error::UnknownClip { clip }
        | Error::AtBoundary { clip, .. }
        | Error::FadesTooLong { clip, .. }
        | Error::NoNeighbour { clip, .. } => Some(one("clip", clip)),
        Error::ClipNotOnTrack { track, clip } => Some(pair(("track", track), ("clip", clip))),
        Error::Collision { clip, with } => Some(pair(("clip", clip), ("with", with))),
        Error::SourceExhausted { .. } | Error::UnknownMedia { .. } | Error::WrongMedia { .. } => {
            Some(media_details(error))
        }
        Error::Link(ref link) => link_details(link),
        Error::Name(ref name) => Some(name_details(name)),
        Error::Nest(nest) => nest::details(nest),
    }
}

/// Le nom cherché, et les pistes qui le portent quand il y en a trop :
/// l'agent choisit alors par identifiant.
fn name_details(name: &NameError) -> Value {
    match name {
        NameError::UnknownTrackName { name } => named([("name", json!(name))]),
        NameError::AmbiguousTrackName { name, tracks } => {
            let tracks: Vec<Value> = tracks.iter().map(|track| text(*track)).collect();
            named([("name", json!(name)), ("tracks", json!(tracks))])
        }
    }
}

/// Les identifiants des règles du média, que `details` route ici :
/// `WrongMedia` en porte trois, que rustfmt écrit sur cinq lignes
/// (`struct_lit_width`), et `details` passerait ses quarante lignes.
fn media_details(error: &Error) -> Value {
    match *error {
        Error::SourceExhausted { clip, media } | Error::UnknownMedia { clip, media } => {
            pair(("clip", clip), ("media", media))
        }
        Error::WrongMedia {
            clip,
            media,
            expected,
        } => named([
            ("clip", text(clip)),
            ("media", text(media)),
            ("expected", text(expected)),
        ]),
        // `details` ne route ici que les trois règles du média, et le test
        // sur un exemplaire de chaque variante passe par chacune.
        _ => unreachable!("règle sans média : {error:?}"),
    }
}

/// Les identifiants des règles d'un calque, sous les noms de leurs champs,
/// comme ceux des autres `unknown_*`.
fn layer_details(layer: LayerError) -> Value {
    match layer {
        LayerError::LayerOverlap { track, a, b } => overlap(track, a, b),
        LayerError::UnknownLayer { layer } => one("layer", layer),
    }
}

/// Le membre d'un lien échoué porte aussi le refus qu'il enveloppe, comme
/// une erreur d'outil : l'agent y lit le code de la règle qui a refusé.
fn link_details(link: &LinkError) -> Option<Value> {
    match *link {
        LinkError::TooFewMembers { .. } => None,
        LinkError::AlreadyLinked { clip, group } => Some(pair(("clip", clip), ("group", group))),
        LinkError::NotLinked { clip } | LinkError::LinkIndexMismatch { clip } => {
            Some(one("clip", clip))
        }
        LinkError::SameTrackLink { track, a, b } => Some(overlap(track, a, b)),
        LinkError::LinkFailed { member, ref source } => {
            let refusal = ToolError::from((**source).clone());
            Some(named([
                ("member", text(member)),
                ("source", json!(refusal)),
            ]))
        }
        LinkError::DuplicateLinkGroup { id } => Some(one("id", id)),
    }
}

pub(super) fn one(key: &str, id: impl Serialize) -> Value {
    named([(key, text(id))])
}

pub(super) fn pair(first: (&str, impl Serialize), second: (&str, impl Serialize)) -> Value {
    named([(first.0, text(first.1)), (second.0, text(second.1))])
}

/// Une piste et les deux entités qui s'y disputent un instant.
fn overlap(track: TrackId, a: impl Serialize, b: impl Serialize) -> Value {
    named([("track", text(track)), ("a", text(a)), ("b", text(b))])
}

fn named<const N: usize>(fields: [(&str, Value); N]) -> Value {
    let object: Map<String, Value> = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    Value::Object(object)
}

#[cfg(test)]
mod tests;
