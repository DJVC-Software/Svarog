//! Le temps d'un clip sur le fil (SV-428) : son sens et sa rampe par
//! `set_clip`, l'image figée par `insert { freeze }`.

use rmcp::model::JsonObject;
use serde_json::Value;
use svarog_timeline::SpeedRamp;

use super::{fields, text, time};
use crate::domain::{ItemId, Op};

/// L'appel du sens, de la rampe ou de l'image figée que `op` porte ;
/// vide pour une autre opération, que `request.rs` ne lui passe pas.
pub(super) fn timing(op: &Op) -> JsonObject {
    match op {
        Op::Reverse { clip, reverse: on } => reverse(clip, *on),
        Op::Ramp { clip, ramp: name } => ramp(clip, *name),
        Op::Freeze { .. } => freeze(op).unwrap_or_default(),
        _ => JsonObject::new(),
    }
}

/// Le sens `reverse` du clip `clip`.
fn reverse(clip: &ItemId, reverse: bool) -> JsonObject {
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("reverse", Value::Bool(reverse)),
    ])
}

/// La rampe `ramp` du clip `clip`, sous le nom que l'outil lit.
fn ramp(clip: &ItemId, ramp: SpeedRamp) -> JsonObject {
    let name = match ramp {
        SpeedRamp::Rising => "rising",
        SpeedRamp::Falling => "falling",
        SpeedRamp::Montage => "montage",
    };
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("ramp", text(name)),
    ])
}

/// L'image figée de `op`, ce qui suit reculant sur toutes les pistes.
fn freeze(op: &Op) -> Option<JsonObject> {
    let Op::Freeze {
        track,
        at,
        media,
        start,
        hold,
    } = op
    else {
        return None;
    };
    let source = fields([("media_id", text(media)), ("start", time(*start))]);
    Some(fields([
        ("op", text("insert")),
        ("track_id", text(&track.0)),
        ("at", time(*at)),
        ("source", Value::Object(source)),
        ("freeze", time(*hold)),
        ("ripple_all_tracks", Value::Bool(true)),
    ]))
}
