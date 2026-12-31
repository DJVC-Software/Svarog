//! Copier, coller, dupliquer la sélection (SV-399, SV-404), chacun un
//! seul appel.
//!
//! **Une copie ne garde que ce qu'un appel repose** : la piste de chaque
//! clip, son média, la part qu'il en joue, et son écart au premier clip
//! copié. `overwrite` et `insert` posent un clip à 100 %, sans fondu, à la
//! vitesse 1 : un clip dont la vitesse n'est pas 1 ne se copie pas, sa
//! durée collée ne serait pas la sienne. Les autres clips de la sélection
//! se copient sans lui.
//!
//! **Coller écrase à la tête de lecture** (`overwrite`), chaque clip sur sa
//! piste d'origine, décalé de son écart, comme Premiere : la sélection
//! garde sa forme, et rien ne se décale sur les autres pistes.
//! **Dupliquer insère chaque copie juste après son clip** (`insert`), comme
//! `CapCut` : ce qui suit sur sa piste recule d'autant.
//!
//! **Plusieurs clips, un appel** (`batch.rs`) : un lot, qu'un seul Ctrl+Z
//! défait (SV-403).

use std::cmp::Reverse;

use svarog_timeline::{TimeRange, Timecode};

use super::{Edit, Op, Placed, lane};
use crate::domain::grip::Stage;
use crate::domain::scene::{Block, ItemId, Lane, Scene, TrackId};
use crate::domain::snap::Magnet;

/// Ce que Ctrl+C a pris de la sélection : de quoi la reposer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// Les clips copiés, dans l'ordre de la sélection.
    pieces: Vec<Piece>,
}

/// Un clip copié.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    /// La piste d'où il vient, où il se colle.
    track: TrackId,
    /// L'identifiant de son média.
    media: String,
    /// La part du média qu'il joue.
    source: TimeRange,
    /// Son début moins celui du premier clip copié.
    offset: Timecode,
}

impl Copied {
    /// La copie des clips `clips` ; `None` si aucun ne se copie : absent de
    /// la scène, sans média ni source, ou à une vitesse autre que 1.
    #[must_use]
    pub fn of(scene: &Scene, clips: &[ItemId]) -> Option<Self> {
        let found: Vec<(&Lane, &Block, String, TimeRange)> = clips
            .iter()
            .filter_map(|clip| {
                let (lane, block) = clip_of(scene, clip)?;
                let (media, source) = plain(block)?;
                Some((lane, block, media, source))
            })
            .collect();
        let first = found
            .iter()
            .map(|(_, block, ..)| block.span.start())
            .min()?;
        let pieces = found.into_iter().map(|(lane, block, media, source)| {
            Some(Piece {
                track: lane.track_id.clone(),
                media,
                source,
                offset: block.span.start().checked_sub(first).ok()?,
            })
        });
        Some(Self {
            pieces: pieces.collect::<Option<_>>()?,
        })
    }
}

impl Edit {
    /// Le collage de `copied` à la tête de lecture de `stage`, posée sur la
    /// trame la plus proche ; `None` si la piste d'un clip copié est absente
    /// ou verrouillée.
    ///
    /// Sa garde est vide : l'instant est celui de la tête de lecture, et
    /// `overwrite` ne heurte rien, il recouvre.
    #[must_use]
    pub fn paste(scene: &Scene, copied: &Copied, stage: &Stage) -> Option<Self> {
        let at = Magnet::new(scene.frame_rate(), stage.view)
            .snap(stage.playhead, &[])
            .ok()?;
        let ops = copied.pieces.iter().map(|piece| {
            lane(scene, &piece.track).filter(|lane| !lane.locked)?;
            Some(Op::Overwrite {
                track: piece.track.clone(),
                at: at.checked_add(piece.offset).ok()?,
                media: piece.media.clone(),
                source: piece.source,
            })
        });
        Some(Self::together(ops.collect::<Option<_>>()?, Vec::new()))
    }

    /// La copie de chacun des clips `clips` insérée juste après lui sur sa
    /// piste ; `None` si aucun ne se duplique : comme `Copied::of`, ou
    /// sur une piste verrouillée.
    ///
    /// Les insertions partent de la plus tardive à la plus précoce : une
    /// insertion recule ce qui la suit sur sa piste, et la fin d'un clip
    /// dont la copie reste à poser ne doit pas avoir bougé. Sa garde est
    /// chaque clip : sa fin, lue de la scène, est l'instant de l'insertion.
    #[must_use]
    pub fn duplicate(scene: &Scene, clips: &[ItemId]) -> Option<Self> {
        let mut found: Vec<(Op, Placed)> = clips
            .iter()
            .filter_map(|clip| {
                let (lane, block) = clip_of(scene, clip).filter(|(lane, _)| !lane.locked)?;
                let (media, source) = plain(block)?;
                Some(inserted(lane, block, media, source))
            })
            .collect();
        if found.is_empty() {
            return None;
        }
        found.sort_by_key(|(_, placed)| Reverse(placed.span.end()));
        let (ops, guard) = found.into_iter().unzip();
        Some(Self::together(ops, guard))
    }
}

/// L'insertion de la copie de `block` juste après lui, et sa garde.
fn inserted(lane: &Lane, block: &Block, media: String, source: TimeRange) -> (Op, Placed) {
    let op = Op::Insert {
        track: lane.track_id.clone(),
        at: block.span.end(),
        media,
        source,
    };
    let guard = Placed {
        track: lane.track_id.clone(),
        clip: block.id.clone(),
        span: block.span,
    };
    (op, guard)
}

/// Le clip `clip` de la scène, et sa piste.
fn clip_of<'s>(scene: &'s Scene, clip: &ItemId) -> Option<(&'s Lane, &'s Block)> {
    scene.lanes().iter().find_map(|lane| {
        let block = lane.clips.items().iter().find(|block| block.id == *clip)?;
        Some((lane, block))
    })
}

/// Le média et la source de `block`, s'il lit à la vitesse 1.
fn plain(block: &Block) -> Option<(String, TimeRange)> {
    let speed = block.speed?;
    if speed.num() != i64::from(speed.den().get()) {
        return None;
    }
    Some((block.media.clone()?, block.source?))
}
