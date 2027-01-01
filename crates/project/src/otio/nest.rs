//! Un bloc imbriqué en `Stack.1` dans sa piste (SV-525) : OTIO connaît
//! les piles imbriquées, et Resolve comme Kdenlive les lisent en séquence
//! composée.
//!
//! `source_range` est la partie du contenu que le bloc montre, en temps du
//! contenu, comme celle d'un clip en temps de son média ; les pistes du
//! contenu s'écrivent comme celles du montage, jusqu'à la fin du contenu.
//! Les réglages du bloc lui-même vont dans `metadata.svarog`, comme ceux
//! d'un clip, avec l'identifiant de son média.

use serde::Serialize;
use serde_json::Value;
use svarog_media::Nested;

use super::clip_meta::ClipMeta;
use super::item::LinearTimeWarp;
use super::marker::Marker;
use super::time::TimeRange;
use super::track::{self, Track};
use super::{Context, metadata};
use crate::error::Error;

/// `Stack.1`, à la place d'un clip.
#[derive(Debug, Serialize)]
pub(super) struct Stack {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: String,
    source_range: TimeRange,
    effects: Vec<LinearTimeWarp>,
    markers: Vec<Marker>,
    enabled: bool,
    children: Vec<Track>,
}

/// Ce qu'OTIO ne porte pas du bloc : les réglages de son clip, et le
/// média du projet qui garde son contenu.
#[derive(Serialize)]
struct NestMeta {
    #[serde(flatten)]
    clip: Value,
    nested_media: svarog_timeline::MediaId,
}

/// Le bloc `clip`, dont `nested` est le contenu.
///
/// # Errors
///
/// Celles de l'export d'une piste, sur les pistes du contenu.
pub(super) fn stack(
    clip: &svarog_timeline::Clip,
    nested: &Nested,
    ctx: &Context<'_>,
) -> Result<Stack, Error> {
    let end = nested.nest.duration();
    let children = nested
        .nest
        .tracks()
        .iter()
        .map(|inner| track::export(inner, end, ctx))
        .collect::<Result<_, _>>()?;
    let clip_meta =
        serde_json::to_value(ClipMeta::of(clip)).map_err(|source| Error::Json { source })?;
    Ok(Stack {
        schema: "Stack.1",
        metadata: metadata(NestMeta {
            clip: clip_meta,
            nested_media: clip.media,
        })?,
        name: nested.name.clone(),
        source_range: TimeRange::exact(clip.source, ctx.grid)
            .map_err(|source| Error::OtioTime { source })?,
        effects: Vec::new(),
        markers: Vec::new(),
        enabled: clip.enabled,
        children,
    })
}
