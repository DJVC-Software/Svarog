//! Un exemplaire de chaque variante d'[`Error`], sous-enums compris, par
//! famille de règles : ce sur quoi le test des messages du domaine
//! (`error/tests.rs`) et la table des codes du serveur MCP (ADR 0007)
//! se prouvent exhaustifs. Une variante nouvelle prend son exemplaire ici,
//! dans la liste de sa famille ; `identifiers` et `VARIANTS` du test le
//! réclament.

use std::num::NonZeroU32;

use crate::error::{
    Error, GridError, HistoryError, LayerError, LinkError, NameError, NestError, Operation,
    ParseError, TextError,
};
use crate::frame_rate::FrameRate;
use crate::ids::{ClipId, IdGen, LayerId, LinkGroupId, MarkerId, MediaId, RegionId, TrackId};
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::track::TrackKind;
use crate::trim::Edge;

/// Les identifiants que les exemplaires nomment, tirés une fois : dix
/// valeurs sous dix, pour qu'aucun ne soit le préfixe d'un autre dans un
/// message.
struct Ids {
    track: TrackId,
    clip: ClipId,
    other: ClipId,
    media: MediaId,
    expected: MediaId,
    layer: LayerId,
    other_layer: LayerId,
    marker: MarkerId,
    region: RegionId,
    group: LinkGroupId,
}

impl Ids {
    fn draw() -> Result<Self, Error> {
        let mut ids = IdGen::new();
        Ok(Self {
            track: ids.fresh()?,
            clip: ids.fresh()?,
            other: ids.fresh()?,
            media: ids.fresh()?,
            expected: ids.fresh()?,
            layer: ids.fresh()?,
            other_layer: ids.fresh()?,
            marker: ids.fresh()?,
            region: ids.fresh()?,
            group: ids.fresh()?,
        })
    }
}

fn seconds(num: i64) -> Result<Timecode, Error> {
    Timecode::new(num, 1)
}

/// Les règles du temps et des rapports.
fn time_samples() -> Result<Vec<Error>, Error> {
    let two = NonZeroU32::new(2).ok_or(Error::ZeroDenominator)?;
    Ok(vec![
        Error::ZeroDenominator,
        GridError::ZeroFrameRate.into(),
        GridError::Precision {
            value: Timecode::new(1, 3)?,
            unit: Timecode::new(1, 2)?,
        }
        .into(),
        GridError::OffFrame {
            at: Timecode::new(1, 3)?,
            frame: Timecode::new(8, 25)?,
            rate: FrameRate::FPS_25,
        }
        .into(),
        Error::Overflow {
            operation: Operation::Add(Timecode::new(i64::MAX, 1)?, seconds(1)?),
        },
        Error::EmptyRange {
            duration: seconds(0)?,
        },
        Error::NegativeRatio { num: -1, den: two },
        Error::ZeroSpeed,
    ])
}

/// Les règles de forme des réglages et des calques.
fn shape_samples() -> Result<Vec<Error>, Error> {
    Ok(vec![
        Error::ZeroResolution {
            width: 0,
            height: 1_080,
        },
        Error::PositionOutOfImage {
            x: Ratio::new(3, 2)?,
            y: Ratio::new(1, 2)?,
        },
    ])
}

/// Les règles des identifiants : un par entité, et chaque entité là où on
/// la cherche.
fn identity_samples(ids: &Ids) -> Vec<Error> {
    vec![
        Error::IdsExhausted,
        Error::DuplicateMarker { id: ids.marker },
        Error::DuplicateRegion { id: ids.region },
        Error::DuplicateClip { id: ids.clip },
        Error::DuplicateTrack { id: ids.track },
        Error::ClipIndexMismatch { clip: ids.clip },
        Error::UnknownTrack { track: ids.track },
        Error::SelfDuck { track: ids.track },
        Error::UnknownClip { clip: ids.clip },
        LayerError::UnknownLayer { layer: ids.layer }.into(),
        Error::ClipNotOnTrack {
            track: ids.track,
            clip: ids.clip,
        },
        Error::UnknownMedia {
            clip: ids.clip,
            media: ids.media,
        },
        Error::WrongMedia {
            clip: ids.clip,
            media: ids.media,
            expected: ids.expected,
        },
    ]
}

/// Les règles d'une piste : ce qu'elle porte, et où.
fn track_samples(ids: &Ids) -> Result<Vec<Error>, Error> {
    Ok(vec![
        Error::Overlap {
            track: ids.track,
            a: ids.clip,
            b: ids.other,
        },
        LayerError::LayerOverlap {
            track: ids.track,
            a: ids.layer,
            b: ids.other_layer,
        }
        .into(),
        Error::NoCutAt {
            track: ids.track,
            at: seconds(2)?,
        },
        Error::TransitionTooLong {
            at: seconds(2)?,
            max: seconds(1)?,
        },
        Error::WrongTrackKind {
            track: ids.track,
            kind: TrackKind::Audio,
            expected: TrackKind::Text,
        },
        Error::NoClipAt {
            track: ids.track,
            at: seconds(2)?,
        },
        Error::TrackLocked { track: ids.track },
    ])
}

/// Les règles d'un clip posé : ce que couper, rogner, déplacer et glisser
/// lui demandent.
fn clip_samples(ids: &Ids) -> Result<Vec<Error>, Error> {
    Ok(vec![
        Error::AtBoundary {
            clip: ids.clip,
            at: seconds(2)?,
        },
        Error::Collision {
            clip: ids.clip,
            with: ids.other,
        },
        Error::SourceExhausted {
            clip: ids.clip,
            media: ids.media,
        },
        Error::NoNeighbour {
            clip: ids.clip,
            edge: Edge::Out,
        },
        Error::FadesTooLong {
            clip: ids.clip,
            max: seconds(2)?,
        },
    ])
}

/// Les sous-enums, enveloppés comme les opérations les rendent.
fn wrapped_samples(ids: &Ids) -> Vec<Error> {
    vec![
        LinkError::TooFewMembers { found: 1 }.into(),
        LinkError::AlreadyLinked {
            clip: ids.clip,
            group: ids.group,
        }
        .into(),
        LinkError::NotLinked { clip: ids.clip }.into(),
        LinkError::SameTrackLink {
            track: ids.track,
            a: ids.clip,
            b: ids.other,
        }
        .into(),
        LinkError::LinkFailed {
            member: ids.other,
            source: Box::new(Error::TrackLocked { track: ids.track }),
        }
        .into(),
        LinkError::DuplicateLinkGroup { id: ids.group }.into(),
        LinkError::LinkIndexMismatch { clip: ids.clip }.into(),
        ParseError::InvalidColor {
            text: "#12345".to_owned(),
        }
        .into(),
        ParseError::InvalidRatio {
            text: "1/0".to_owned(),
        }
        .into(),
        ParseError::InvalidDecimal {
            text: "N/A".to_owned(),
        }
        .into(),
        HistoryError::NothingToUndo.into(),
        HistoryError::NothingToRedo.into(),
        TextError::TooLong { len: 2_001 }.into(),
        // Le NUL mesuré par SV-212 : son point de code, puisque le
        // caractère lui-même ne se lit dans aucun message.
        TextError::ControlChar { code: 0, index: 6 }.into(),
        TextError::MotionDuration { num: 3, den: 1 }.into(),
    ]
}

fn name_samples(ids: &Ids) -> Vec<Error> {
    vec![
        NameError::UnknownTrackName {
            name: "Voix".to_owned(),
        }
        .into(),
        NameError::AmbiguousTrackName {
            name: "Voix".to_owned(),
            tracks: vec![ids.track, ids.track],
        }
        .into(),
    ]
}

fn nest_samples(ids: &Ids) -> Vec<Error> {
    vec![
        NestError::Empty.into(),
        NestError::NoPicture.into(),
        NestError::WrongKind { track: ids.track }.into(),
        NestError::Transition { clip: ids.clip }.into(),
        NestError::SplitsLink {
            clip: ids.clip,
            group: ids.group,
        }
        .into(),
        NestError::Stale.into(),
        NestError::Retimed { clip: ids.clip }.into(),
        NestError::NotABlock { media: ids.media }.into(),
    ]
}

/// Un exemplaire de chaque variante d'[`Error`], sous-enums compris, une
/// variante par exemplaire et chaque identifiant sous dix.
///
/// # Errors
///
/// Aucune par construction ; le `Result` est celui des écritures du domaine
/// que les exemplaires rejouent au lieu de les contourner.
pub fn errors() -> Result<Vec<Error>, Error> {
    let ids = Ids::draw()?;
    let mut all = time_samples()?;
    all.extend(shape_samples()?);
    all.extend(identity_samples(&ids));
    all.extend(track_samples(&ids)?);
    all.extend(clip_samples(&ids)?);
    all.extend(wrapped_samples(&ids));
    all.extend(name_samples(&ids));
    all.extend(nest_samples(&ids));
    Ok(all)
}
