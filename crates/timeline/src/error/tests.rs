//! Chaque variante d'[`Error`], sous-enums compris, construite une fois
//! (`fixtures::errors`) : son message est non vide, sans point final, et
//! montre chaque identifiant qu'elle porte. Le `match` d'`identifiers` n'a
//! pas de joker : une variante nouvelle ne compile pas sans son bras. Un
//! bras n'est pas un exemplaire : `VARIANTS` compte les variantes, et un
//! exemplaire manquant fait échouer le test. Quand ce `match` atteint ses
//! quarante lignes, c'est un sous-enum à découper par responsabilité,
//! comme [`LinkError`], pas un joker à poser.

use std::collections::BTreeSet;

use crate::fixtures::errors;
use crate::ids::{AnyId, ClipId};

use super::*;

type TestResult = Result<(), Error>;

/// Les variantes d'[`Error`], sous-enums compris : 30 propres, 3 de
/// [`GridError`], 2 de [`LayerError`], 7 de [`LinkError`], 3 de
/// [`ParseError`], 2 de [`HistoryError`], 2 de [`TextError`], 2 de
/// [`NameError`], 8 de [`NestError`].
const VARIANTS: usize = 60;

/// Les identifiants que la variante porte, et que son message montre.
fn identifiers(error: &Error) -> Vec<AnyId> {
    match *error {
        Error::ZeroDenominator
        | Error::ZeroSpeed
        | Error::IdsExhausted
        | Error::ZeroResolution { .. }
        | Error::Grid(
            GridError::ZeroFrameRate | GridError::Precision { .. } | GridError::OffFrame { .. },
        )
        | Error::Overflow { .. }
        | Error::EmptyRange { .. }
        | Error::NegativeRatio { .. }
        | Error::PositionOutOfImage { .. }
        | Error::TransitionTooLong { .. }
        | Error::History(HistoryError::NothingToUndo | HistoryError::NothingToRedo) => vec![],
        Error::Overlap { track, a, b } => vec![track.into(), a.into(), b.into()],
        Error::Layer(layer) => layer_identifiers(layer),
        Error::DuplicateMarker { id } => vec![id.into()],
        Error::DuplicateRegion { id } => vec![id.into()],
        Error::DuplicateClip { id } => vec![id.into()],
        Error::DuplicateTrack { id } => vec![id.into()],
        Error::NoCutAt { track, .. }
        | Error::NoClipAt { track, .. }
        | Error::UnknownTrack { track }
        | Error::SelfDuck { track }
        | Error::TrackLocked { track }
        | Error::WrongTrackKind { track, .. } => vec![track.into()],
        Error::ClipIndexMismatch { clip }
        | Error::UnknownClip { clip }
        | Error::AtBoundary { clip, .. }
        | Error::FadesTooLong { clip, .. }
        | Error::NoNeighbour { clip, .. } => vec![clip.into()],
        Error::ClipNotOnTrack { track, clip } => vec![track.into(), clip.into()],
        Error::Collision { clip, with } => vec![clip.into(), with.into()],
        Error::SourceExhausted { .. } | Error::UnknownMedia { .. } | Error::WrongMedia { .. } => {
            media_identifiers(error)
        }
        Error::Parse(_) | Error::Text(_) | Error::Name(_) | Error::Nest(_) | Error::Link(_) => {
            wrapped_identifiers(error)
        }
    }
}

/// Les sous-enums sans identifiant ou presque, qu'`identifiers` route ici
/// pour tenir ses quarante lignes.
fn wrapped_identifiers(error: &Error) -> Vec<AnyId> {
    match error {
        Error::Parse(parse) => parse_identifiers(parse),
        Error::Text(text) => text_identifiers(text),
        Error::Name(name) => name_identifiers(name),
        Error::Nest(nest) => nest_identifiers(nest),
        Error::Link(link) => link_identifiers(link),
        // `identifiers` ne route ici que ces cinq sous-enums, et le test
        // sur un exemplaire de chaque variante passe par chacun.
        _ => unreachable!("règle hors des trois sous-enums : {error:?}"),
    }
}

/// Un nom inconnu ne porte que le nom ; un nom ambigu, les pistes qui le
/// portent.
fn name_identifiers(name: &NameError) -> Vec<AnyId> {
    match name {
        NameError::UnknownTrackName { .. } => vec![],
        NameError::AmbiguousTrackName { tracks, .. } => {
            tracks.iter().map(|track| (*track).into()).collect()
        }
    }
}

/// Les règles d'un bloc imbriqué (SV-525). Sans joker, comme le `match`
/// qui route ici.
fn nest_identifiers(nest: &NestError) -> Vec<AnyId> {
    match *nest {
        NestError::Empty | NestError::NoPicture | NestError::Stale => vec![],
        NestError::WrongKind { track } => vec![track.into()],
        NestError::Transition { clip } | NestError::Retimed { clip } => vec![clip.into()],
        NestError::SplitsLink { clip, group } => vec![clip.into(), group.into()],
        NestError::NotABlock { media } => vec![media.into()],
    }
}

/// Une règle du contenu d'un calque ne porte aucun identifiant : son
/// message dit la longueur ou le caractère refusé, jamais le texte. Sans
/// joker, comme le `match` qui route ici.
fn text_identifiers(text: &TextError) -> Vec<AnyId> {
    match *text {
        TextError::TooLong { .. }
        | TextError::ControlChar { .. }
        | TextError::MotionDuration { .. } => vec![],
    }
}

/// Les identifiants des règles du média, qu'`identifiers` route ici :
/// `WrongMedia` en porte trois, et son motif ne tient pas sur une ligne
/// du `match`.
fn media_identifiers(error: &Error) -> Vec<AnyId> {
    match *error {
        Error::SourceExhausted { clip, media } | Error::UnknownMedia { clip, media } => {
            vec![clip.into(), media.into()]
        }
        Error::WrongMedia {
            clip,
            media,
            expected,
        } => vec![clip.into(), media.into(), expected.into()],
        // `identifiers` ne route ici que les trois règles du média.
        _ => unreachable!("règle sans média : {error:?}"),
    }
}

/// Les règles d'un calque parmi les autres. Sans joker, comme le `match`
/// qui route ici.
fn layer_identifiers(layer: LayerError) -> Vec<AnyId> {
    match layer {
        LayerError::LayerOverlap { track, a, b } => vec![track.into(), a.into(), b.into()],
        LayerError::UnknownLayer { layer } => vec![layer.into()],
    }
}

/// Une forme écrite refusée ne porte aucun identifiant : le texte refusé
/// suffit à la nommer. Sans joker, comme le `match` qui route ici.
fn parse_identifiers(parse: &ParseError) -> Vec<AnyId> {
    match *parse {
        ParseError::InvalidColor { .. }
        | ParseError::InvalidRatio { .. }
        | ParseError::InvalidDecimal { .. } => vec![],
    }
}

fn link_identifiers(link: &LinkError) -> Vec<AnyId> {
    match *link {
        LinkError::TooFewMembers { .. } => vec![],
        LinkError::AlreadyLinked { clip, group } => vec![clip.into(), group.into()],
        LinkError::NotLinked { clip } | LinkError::LinkIndexMismatch { clip } => vec![clip.into()],
        LinkError::SameTrackLink { track, a, b } => vec![track.into(), a.into(), b.into()],
        LinkError::LinkFailed { member, ref source } => member_identifiers(member, source),
        LinkError::DuplicateLinkGroup { id } => vec![id.into()],
    }
}

/// Le membre qui a refusé, puis les identifiants de son refus, dont le
/// message enveloppe le sien.
fn member_identifiers(member: ClipId, source: &Error) -> Vec<AnyId> {
    let mut ids = vec![member.into()];
    ids.extend(identifiers(source));
    ids
}

/// La variante seule, sous-enum compris : `Link(AlreadyLinked`, sans ses
/// champs.
fn variant(error: &Error) -> String {
    let debug = format!("{error:?}");
    debug.split([' ', '{']).next().unwrap_or("").to_owned()
}

#[test]
fn every_variant_has_a_message_without_final_period_that_names_its_identifiers() -> TestResult {
    let mut seen = BTreeSet::new();
    for error in errors()? {
        let message = error.to_string();
        assert!(!message.is_empty(), "{error:?} : message vide");
        assert!(!message.ends_with('.'), "« {message} » : point final");
        for id in identifiers(&error) {
            assert!(
                message.contains(&id.to_string()),
                "« {message} » : {id} manque"
            );
        }
        assert!(seen.insert(variant(&error)), "{error:?} : deux exemplaires");
    }
    assert_eq!(seen.len(), VARIANTS, "variantes sans exemplaire");
    Ok(())
}
