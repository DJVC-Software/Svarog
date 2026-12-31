//! Jusqu'où un roll, un slip ou un slide peut aller (SV-482) : ce que la
//! source de chaque clip touché laisse, lu dans la scène à l'appui.
//!
//! **Le glissé s'arrête à la limite au lieu d'échouer au relâcher.** Le
//! rognage laisse le serveur juger un bord tiré trop loin (`reach.rs`) ;
//! ces trois gestes, eux, sont des gestes de précision : un roll qui
//! demande deux images de plus que le média n'en a ne doit pas tout
//! perdre. L'écart proposé est donc ramené dans ses bornes, et la bulle
//! dit qu'il y est arrêté.
//!
//! **Les bornes viennent de la scène, sur la grille des trames.** Une
//! borne qui s'éloigne a pour place ce que la source laisse au-delà d'elle
//! dans son média, rapportée à la piste par la vitesse du clip (`trim`
//! fait de même), l'autre borne si le clip est lu à l'envers (SV-428) ;
//! une borne qui rentre s'arrête une trame avant l'autre, pour qu'il
//! reste un clip. Un slip déplace la source elle-même, de son temps à
//! elle : il s'arrête à zéro et à la fin du média. Un média que le
//! catalogue ne nomme pas ne borne rien de son côté, et le serveur juge.

use svarog_timeline::{Edge, Error, FrameRate, Timecode};

use crate::domain::scene::{Block, ItemId, Scene};

/// Les bornes d'un écart : `low` au plus vers le début, `high` au plus
/// vers la fin ; `None` d'un côté qu'aucune source ne borne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bounds {
    pub(super) low: Option<Timecode>,
    pub(super) high: Option<Timecode>,
}

impl Bounds {
    /// Aucune borne.
    pub(super) const OPEN: Self = Self {
        low: None,
        high: None,
    };

    /// Ce que `self` et `other` admettent tous deux.
    pub(super) fn meet(self, other: Self) -> Self {
        let tighter = |one: Option<Timecode>,
                       two: Option<Timecode>,
                       pick: fn(Timecode, Timecode) -> Timecode| {
            match (one, two) {
                (Some(one), Some(two)) => Some(pick(one, two)),
                (one, two) => one.or(two),
            }
        };
        Self {
            low: tighter(self.low, other.low, Timecode::max),
            high: tighter(self.high, other.high, Timecode::min),
        }
    }

    /// `delta` ramené dans les bornes.
    pub(super) fn clamp(self, delta: Timecode) -> Timecode {
        let raised = self.low.map_or(delta, |low| delta.max(low));
        self.high.map_or(raised, |high| raised.min(high))
    }
}

/// Les bornes de l'écart de la borne `edge` du clip `clip`, vers la fin si
/// positif : de quoi s'éloigner de l'autre borne d'un côté, de quoi s'en
/// rapprocher de l'autre.
pub(super) fn edge(scene: &Scene, clip: &ItemId, edge: Edge) -> Result<Bounds, Error> {
    let Some(block) = find(scene, clip) else {
        return Ok(Bounds::OPEN);
    };
    let rate = scene.frame_rate();
    let outward = outward(scene, block, edge)?
        .map(|room| floor(room, rate))
        .transpose()?;
    let inward = block.span.duration().checked_sub(frame(rate)?)?;
    let inward = Some(floor(inward.max(Timecode::ZERO), rate)?);
    Ok(match edge {
        Edge::In => Bounds {
            low: outward.map(negate).transpose()?,
            high: inward,
        },
        Edge::Out => Bounds {
            low: inward.map(negate).transpose()?,
            high: outward,
        },
    })
}

/// Les bornes d'un slip du clip `clip`, en temps de sa source : de zéro à
/// la fin de son média.
pub(super) fn slip(scene: &Scene, clip: &ItemId) -> Result<Bounds, Error> {
    let Some(block) = find(scene, clip) else {
        return Ok(Bounds::OPEN);
    };
    let Some(source) = block.source else {
        return Ok(Bounds::OPEN);
    };
    let rate = scene.frame_rate();
    let low = Some(negate(floor(source.start().max(Timecode::ZERO), rate)?)?);
    let left = media(scene, block).map(|length| length.checked_sub(source.end()));
    let high = left
        .transpose()?
        .map(|left| floor(left.max(Timecode::ZERO), rate))
        .transpose()?;
    Ok(Bounds { low, high })
}

/// Ce que la source du clip `block` laisse au-delà de sa borne `edge`, en
/// temps de piste ; `None` si le catalogue ne dit pas la durée du média.
fn outward(scene: &Scene, block: &Block, edge: Edge) -> Result<Option<Timecode>, Error> {
    let Some(source) = block.source else {
        return Ok(None);
    };
    // À l'envers, la borne d'entrée sur la piste est la fin de la source.
    let before = matches!((edge, block.reverse), (Edge::In, false) | (Edge::Out, true));
    let room = if before {
        Some(source.start())
    } else {
        media(scene, block)
            .map(|length| length.checked_sub(source.end()))
            .transpose()?
    };
    let track = |room: Timecode| match block.speed {
        Some(speed) => room.max(Timecode::ZERO).checked_div(speed),
        None => Ok(room.max(Timecode::ZERO)),
    };
    room.map(track).transpose()
}

/// Le clip `clip` de la scène.
fn find<'s>(scene: &'s Scene, clip: &ItemId) -> Option<&'s Block> {
    let clips = scene.lanes().iter().flat_map(|lane| lane.clips.items());
    clips.into_iter().find(|block| block.id == *clip)
}

/// La durée du média du clip `block`, telle que le catalogue la dit.
fn media(scene: &Scene, block: &Block) -> Option<Timecode> {
    let id = block.media.as_ref()?;
    let found = scene.facts().media.iter().find(|medium| medium.id == *id);
    found.map(|medium| medium.duration)
}

/// La durée d'une trame à `rate`.
fn frame(rate: FrameRate) -> Result<Timecode, Error> {
    Timecode::from_frames(1, rate)
}

/// `span`, positif, ramené à la trame qui le contient : une borne n'est
/// jamais passée.
fn floor(span: Timecode, rate: FrameRate) -> Result<Timecode, Error> {
    Timecode::from_frames(span.frame_containing(rate)?, rate)
}

/// `-span`.
fn negate(span: Timecode) -> Result<Timecode, Error> {
    Timecode::ZERO.checked_sub(span)
}
