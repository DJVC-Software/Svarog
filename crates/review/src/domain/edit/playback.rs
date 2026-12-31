//! Ce que la fenêtre fait du temps d'un clip (SV-428) : le lire à
//! l'envers, le rejouer en rampe de vitesse, et figer l'image qu'il montre
//! à la tête de lecture, sous les règles de `clip.rs` : un clip nommé par
//! son identifiant, sans garde, et rien sur une piste verrouillée.
//!
//! **Figer, c'est couper puis insérer**, en un seul lot : le clip se coupe
//! à la tête de lecture, puis une image fixe de la trame qu'il y montre
//! s'insère là (`insert { freeze }`), ce qui suit reculant sur toutes les
//! pistes, pour qu'un son lié reste en face de son image. Un seul
//! `timeline_undo` défait les deux.

use svarog_timeline::{SpeedRamp, Timecode, TrackKind};

use super::clip::open_clip;
use super::{Edit, Op};
use crate::domain::scene::{Block, ItemId, Lane, Scene};

/// La durée d'une image figée que rien n'a réglée, en secondes : deux.
pub const FREEZE_HOLD: &str = "2";

impl Edit {
    /// Le clip `clip` retourné : à l'envers s'il était à l'endroit, et
    /// l'inverse ; `None` si la scène ne le porte pas ou si sa piste est
    /// verrouillée.
    #[must_use]
    pub fn reverse(scene: &Scene, clip: &ItemId) -> Option<Self> {
        let block = open_clip(scene, clip)?;
        Some(Self {
            op: Op::Reverse {
                clip: clip.clone(),
                reverse: !block.reverse,
            },
            guard: Vec::new(),
        })
    }

    /// Le clip `clip` rejoué selon `ramp` ; `None` comme [`Edit::reverse`],
    /// ou pour une image figée, qu'aucune vitesse ne fait varier.
    #[must_use]
    pub fn ramp(scene: &Scene, clip: &ItemId, ramp: SpeedRamp) -> Option<Self> {
        let block = open_clip(scene, clip)?;
        (!block.freeze).then(|| Self {
            op: Op::Ramp {
                clip: clip.clone(),
                ramp,
            },
            guard: Vec::new(),
        })
    }

    /// L'image que le clip vidéo `clip` montre en `playhead`, figée
    /// `hold` à cet instant, ce qui suit reculant d'autant ; `None` si la
    /// tête de lecture n'est pas dans le clip, s'il est déjà figé, ou dans
    /// les cas de [`Edit::reverse`].
    #[must_use]
    pub fn freeze(
        scene: &Scene,
        clip: &ItemId,
        playhead: Timecode,
        hold: Timecode,
    ) -> Option<Self> {
        let (lane, block) = video_clip(scene, clip)?;
        let inside = block.span.start() <= playhead && playhead < block.span.end();
        if !inside || block.freeze || hold <= Timecode::ZERO {
            return None;
        }
        let start = shown(scene, block, playhead)?;
        let frozen = Op::Freeze {
            track: lane.track_id.clone(),
            at: playhead,
            media: block.media.clone()?,
            start,
            hold,
        };
        let ops = if playhead == block.span.start() {
            vec![frozen]
        } else {
            let track = lane.track_id.clone();
            vec![
                Op::Split {
                    track,
                    at: playhead,
                },
                frozen,
            ]
        };
        Some(Self {
            op: Op::Batch(ops),
            guard: Vec::new(),
        })
    }
}

/// Le clip `clip` d'une piste vidéo ouverte, et cette piste.
fn video_clip<'s>(scene: &'s Scene, clip: &ItemId) -> Option<(&'s Lane, &'s Block)> {
    let open = scene.lanes().iter().filter(|lane| !lane.locked);
    let mut video = open.filter(|lane| lane.kind == TrackKind::Video);
    video.find_map(|lane| {
        let block = lane.clips.items().iter().find(|block| block.id == *clip)?;
        Some((lane, block))
    })
}

/// L'instant de la source que `block` montre en `playhead` : la trame de
/// la timeline qui le contient, lue depuis la fin à l'envers.
fn shown(scene: &Scene, block: &Block, playhead: Timecode) -> Option<Timecode> {
    let (source, speed) = (block.source?, block.speed?);
    let rate = scene.frame_rate();
    let read = playhead
        .checked_sub(block.span.start())
        .and_then(|offset| offset.checked_mul_ratio(speed))
        .ok()?;
    let at = if block.reverse {
        let frame = Timecode::from_frames(1, rate).ok()?;
        source
            .end()
            .checked_sub(read)
            .and_then(|at| at.checked_sub(frame))
            .ok()?
    } else {
        source.start().checked_add(read).ok()?
    };
    let frame = at.frame_containing(rate).ok()?;
    let snapped = Timecode::from_frames(frame, rate).ok()?;
    Some(snapped.max(source.start()))
}
