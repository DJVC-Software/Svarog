//! Les codes des règles d'un bloc imbriqué (SV-525), et les identifiants
//! que chacune nomme. Sans joker, comme la table qui route ici.

use serde_json::Value;
use svarog_timeline::NestError;

use super::{one, pair};

pub(super) const fn code(nest: NestError) -> &'static str {
    match nest {
        NestError::Empty => "nest_empty",
        NestError::NoPicture => "nest_no_picture",
        NestError::WrongKind { .. } => "nest_wrong_kind",
        NestError::Transition { .. } => "nest_transition",
        NestError::SplitsLink { .. } => "nest_splits_link",
        NestError::Stale => "nest_stale",
        NestError::Retimed { .. } => "nest_retimed",
        NestError::NotABlock { .. } => "not_a_block",
    }
}

pub(super) fn details(nest: NestError) -> Option<Value> {
    match nest {
        NestError::Empty | NestError::NoPicture | NestError::Stale => None,
        NestError::WrongKind { track } => Some(one("track", track)),
        NestError::Transition { clip } | NestError::Retimed { clip } => Some(one("clip", clip)),
        NestError::SplitsLink { clip, group } => Some(pair(("clip", clip), ("group", group))),
        NestError::NotABlock { media } => Some(one("media", media)),
    }
}
