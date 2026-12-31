//! Le slip et le slide à la souris (SV-482) : Alt+glisser le corps d'un
//! clip en glisse le contenu, ses bords en place ; Alt+Maj+glisser le
//! fait coulisser entre ses voisins, qui s'allongent ou raccourcissent
//! d'autant.
//!
//! **Les mêmes appels que le clavier** (`edit/glide.rs`) : un seul `slip`
//! ou `slide`, qui dit ce que la scène a lu. Le slip compte son écart en
//! temps de la source, comme Ctrl+Alt+flèche : une trame de glissé, une
//! trame de la source.
//!
//! **Un slide demande deux voisins** sur la piste du clip, avant et après
//! lui, collés ou non ; sans eux, le serveur le refuserait, et l'appui ne
//! prend rien. Il ne se propage pas aux membres liés : l'aperçu ne montre
//! que le clip et ses deux voisins. Le clip s'aimante par ses deux bords,
//! comme un déplacement.

use svarog_timeline::{Edge, Error, TimeRange, Timecode};

use super::reach::{Proposal, Pull, edges, proposal, trim};
use super::readout::{Gesture, Glided, Readout};
use super::room::{self, Bounds};
use crate::domain::edit::{Edit, Glide, Party, Placed, Preview, lane};
use crate::domain::scene::{ItemId, Scene};

/// Un clip pris pour un slip ou un slide, et jusqu'où il va.
#[derive(Debug)]
pub(super) struct Gliding {
    party: Party,
    glide: Glide,
    bounds: Bounds,
    /// Pour un slide, le voisin d'avant et celui d'après.
    neighbours: Option<(Placed, Placed)>,
}

impl Gliding {
    /// Le clip `clip` pris pour `glide` ; `None` s'il ne se prend pas, ou
    /// pour un slide sans ses deux voisins.
    pub(super) fn take(scene: &Scene, clip: &ItemId, glide: Glide) -> Option<Self> {
        let party = Party::take(scene, clip)?;
        let (bounds, neighbours) = match glide {
            Glide::Slip => {
                let each = party.all().map(|member| room::slip(scene, &member.clip));
                let bounds = each.collect::<Result<Vec<_>, _>>().ok()?;
                (bounds.into_iter().fold(Bounds::OPEN, Bounds::meet), None)
            }
            Glide::Slide => {
                let (before, after) = neighbours(scene, &party.piece)?;
                let ends = room::edge(scene, &before.clip, Edge::Out).ok()?;
                let starts = room::edge(scene, &after.clip, Edge::In).ok()?;
                (ends.meet(starts), Some((before, after)))
            }
        };
        Some(Self {
            party,
            glide,
            bounds,
            neighbours,
        })
    }
}

impl Gliding {
    /// Le geste : un slip, ou un slide.
    pub(super) const fn gesture(&self) -> Gesture {
        match self.glide {
            Glide::Slip => Gesture::Slip,
            Glide::Slide => Gesture::Slide,
        }
    }
}

/// Ce que propose un écart de `pull` sur `gliding`, dans `scene`.
pub(super) fn glided(gliding: &Gliding, scene: &Scene, pull: &Pull) -> Result<Glided, Error> {
    let (gesture, asked) = match &gliding.neighbours {
        None => (Gesture::Slip, pull.magnet.snap(pull.shift, &[])?),
        Some(around) => (Gesture::Slide, slid(gliding, scene, around, pull)?),
    };
    let delta = gliding.bounds.clamp(asked);
    let readout = Readout::of(gesture, (asked, delta), pull)?;
    if delta == Timecode::ZERO {
        return Ok(Glided::still(readout));
    }
    Ok(Glided {
        proposal: Some(proposed(gliding, delta)?),
        readout,
    })
}

/// L'écart aimanté d'un slide : le début ou la fin du clip posés sur un
/// bord d'un autre clip de sa piste, la tête de lecture ou un temps fort.
fn slid(
    gliding: &Gliding,
    scene: &Scene,
    (before, after): &(Placed, Placed),
    pull: &Pull,
) -> Result<Timecode, Error> {
    let piece = &gliding.party.piece;
    let Some(lane) = lane(scene, &piece.track) else {
        return Ok(Timecode::ZERO);
    };
    let along = [before.clone(), after.clone()];
    let length = piece.span.duration();
    let mut targets = Vec::new();
    for edge in edges(&gliding.party, lane, pull, &along) {
        targets.extend([edge, edge.checked_sub(length)?]);
    }
    let at = pull
        .magnet
        .snap(piece.span.start().checked_add(pull.shift)?, &targets)?;
    at.checked_sub(piece.span.start())
}

/// L'opération et l'aperçu de `gliding` décalé de `delta`.
fn proposed(gliding: &Gliding, delta: Timecode) -> Result<Proposal, Error> {
    let party = &gliding.party;
    let placed = match &gliding.neighbours {
        None => party.guard(),
        Some((before, after)) => {
            let piece = &party.piece;
            let moved = TimeRange::new(
                piece.span.start().checked_add(delta)?,
                piece.span.duration(),
            )?;
            let mut placed = vec![Placed {
                span: moved,
                ..piece.clone()
            }];
            for (clip, edge) in [(before, Edge::Out), (after, Edge::In)] {
                if let Some(span) = trim(clip.span, edge, delta)? {
                    placed.push(Placed {
                        span,
                        ..clip.clone()
                    });
                }
            }
            placed
        }
    };
    let Edit { op, guard } = Edit::glided(party, gliding.glide, delta);
    let preview = Preview::Clips {
        placed,
        emptied: Vec::new(),
    };
    Ok(proposal(op, guard, preview))
}

/// Le dernier clip qui finit avant `piece` sur sa piste, et le premier qui
/// commence après lui ; `None` s'il en manque un.
fn neighbours(scene: &Scene, piece: &Placed) -> Option<(Placed, Placed)> {
    let lane = lane(scene, &piece.track)?;
    let others = || {
        lane.clips
            .items()
            .iter()
            .filter(|block| block.id != piece.clip)
    };
    let before = others()
        .filter(|block| block.span.end() <= piece.span.start())
        .max_by_key(|block| block.span.end())?;
    let after = others()
        .filter(|block| block.span.start() >= piece.span.end())
        .min_by_key(|block| block.span.start())?;
    let placed = |block: &crate::domain::scene::Block| Placed {
        track: piece.track.clone(),
        clip: block.id.clone(),
        span: block.span,
    };
    Some((placed(before), placed(after)))
}
