//! Le roll à la souris (SV-482) : le bord commun de deux clips qui se
//! touchent, tiré, déplace leur coupe. Celui qui y finit s'allonge de ce
//! que celui qui y commence perd, et la piste garde sa durée.
//!
//! **Le même lot que Maj+E** (`edit/glide.rs`) : deux `trim` en mode
//! `plain`, le clip qui raccourcit d'abord, en un pas d'historique. Leurs
//! membres liés suivent, chacun de la même borne, comme le serveur les
//! propage : l'aperçu les montre, et leurs sources bornent le geste aussi.
//!
//! **La coupe s'aimante** aux bords des autres clips de la piste, à la
//! tête de lecture et aux temps forts, puis l'écart est ramené dans ce que
//! les sources laissent (`room.rs`).

use svarog_timeline::{Edge, Error, Timecode};

use super::reach::{Proposal, Pull, edges, proposal, trim};
use super::readout::{Gesture, Glided, Readout};
use super::room::{self, Bounds};
use crate::domain::edit::{Cut, Edit, Party, Placed, Preview};
use crate::domain::scene::{Lane, Scene, TrackId};

/// Une coupe prise pour être roulée : ses deux clips, et jusqu'où elle va.
#[derive(Debug)]
pub(super) struct Rolling {
    track: TrackId,
    at: Timecode,
    outgoing: Party,
    incoming: Party,
    bounds: Bounds,
}

impl Rolling {
    /// La coupe `at` de la piste `track` ; `None` si la scène ne la porte
    /// pas, ou si l'un de ses clips, ou un membre, ne se prend pas.
    pub(super) fn take(scene: &Scene, track: &TrackId, at: Timecode) -> Option<Self> {
        let cut = Cut::take(scene, track, at)?;
        let outgoing = Party::take(scene, &cut.outgoing.clip)?;
        let incoming = Party::take(scene, &cut.incoming.clip)?;
        let ends = outgoing.all().map(|clip| (clip, Edge::Out));
        let starts = incoming.all().map(|clip| (clip, Edge::In));
        let bounds = ends
            .chain(starts)
            .try_fold(Bounds::OPEN, |bounds, (clip, edge)| {
                Ok::<_, Error>(bounds.meet(room::edge(scene, &clip.clip, edge)?))
            });
        Some(Self {
            track: track.clone(),
            at,
            outgoing,
            incoming,
            bounds: bounds.ok()?,
        })
    }
}

impl Rolling {
    /// La piste de la coupe.
    pub(super) const fn track(&self) -> &TrackId {
        &self.track
    }
}

/// Ce que propose un écart de `pull` sur la coupe de `rolling`, posée sur
/// la piste `lane`.
pub(super) fn rolled(rolling: &Rolling, lane: &Lane, pull: &Pull) -> Result<Glided, Error> {
    let along: Vec<Placed> = rolling.incoming.all().cloned().collect();
    let targets: Vec<Timecode> = edges(&rolling.outgoing, lane, pull, &along).collect();
    let to = pull
        .magnet
        .snap(rolling.at.checked_add(pull.shift)?, &targets)?;
    let asked = pull.magnet.snap(to.checked_sub(rolling.at)?, &[])?;
    let delta = rolling.bounds.clamp(asked);
    let readout = Readout::of(Gesture::Roll, (asked, delta), pull)?;
    if delta == Timecode::ZERO {
        return Ok(Glided::still(readout));
    }
    Ok(Glided {
        proposal: Some(proposed(rolling, delta)?),
        readout,
    })
}

/// Le lot et l'aperçu de la coupe de `rolling` roulée de `delta`.
fn proposed(rolling: &Rolling, delta: Timecode) -> Result<Proposal, Error> {
    let (mut placed, mut emptied) = (Vec::new(), Vec::new());
    let ends = rolling.outgoing.all().map(|clip| (clip, Edge::Out));
    let starts = rolling.incoming.all().map(|clip| (clip, Edge::In));
    for (clip, edge) in ends.chain(starts) {
        match trim(clip.span, edge, delta)? {
            Some(span) => placed.push(Placed {
                span,
                ..clip.clone()
            }),
            None => emptied.push(clip.clip.clone()),
        }
    }
    let Edit { op, guard } = Edit::rolled(&rolling.outgoing, &rolling.incoming, delta);
    Ok(proposal(op, guard, Preview::Clips { placed, emptied }))
}
