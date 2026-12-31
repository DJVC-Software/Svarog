//! Une sélection déplacée d'un glissé (SV-404) : le clip pris mène, les
//! autres clips choisis suivent du même écart de temps et du même nombre
//! de pistes, et le relâchement rend un seul lot de `move`.
//!
//! **Le clip pris décide de l'écart**, aimanté comme seul ; les autres
//! clips choisis ne l'aimantent pas, ils bougent avec lui. Chacun emporte
//! ses membres liés, comme le serveur les emporte : un clip choisi qui est
//! membre d'un autre clip choisi n'est pas déplacé deux fois.
//!
//! **Les pistes.** Le clip pris va sur la piste visée ; chaque autre va
//! sur la piste au même nombre de rangées de la sienne, comptées comme la
//! fenêtre les montre (SV-442, `Scene::rows`). Si l'une n'existe
//! pas, ou est verrouillée, rien n'est proposé : l'aperçu tombe et le
//! relâchement n'envoie rien. Un clip posé sur une piste d'une autre
//! nature est refusé par le serveur (`wrong_track_kind`), sans rien
//! écrire.
//!
//! **L'ordre des déplacements** : du plus avancé dans le sens du geste au
//! moins avancé, pour qu'aucun ne heurte, en passant, la place qu'un autre
//! clip de la sélection n'a pas encore quittée. Le serveur juge le lot
//! entier, tout ou rien.

use std::cmp::Ordering;

use svarog_timeline::{Error, TimeRange, Timecode};

use super::reach::{self, Proposal, Pull};
use crate::domain::edit::{Edit, Op, Party, Placed, Preview};
use crate::domain::scene::{ItemId, Lane, Scene, TrackId};

/// Le clip pris, et les autres clips choisis qui le suivent.
#[derive(Debug)]
pub(super) struct Flock {
    /// Le clip pris par l'appui.
    pub(super) lead: Party,
    /// Les autres, chacun avec ses membres.
    others: Vec<Party>,
}

impl Flock {
    /// Le clip `lead` et les clips `others` de `scene` ; `None` si l'un ne
    /// se prend pas (`edit/party.rs`) : absent, ou sur une piste
    /// verrouillée, la sienne ou celle d'un membre.
    pub(super) fn take(scene: &Scene, lead: &ItemId, others: &[ItemId]) -> Option<Self> {
        let mut flock = Self {
            lead: Party::take(scene, lead)?,
            others: Vec::new(),
        };
        for other in others {
            if !flock.carries(other) {
                flock.others.push(Party::take(scene, other)?);
            }
        }
        Some(flock)
    }

    /// Vrai si `clip` est déjà déplacé : le clip pris, un autre, ou l'un
    /// de leurs membres.
    fn carries(&self, clip: &ItemId) -> bool {
        let mut parties = std::iter::once(&self.lead).chain(&self.others);
        parties.any(|party| party.all().any(|placed| placed.clip == *clip))
    }
}

/// Le déplacement de la sélection, le clip pris allant sur `lane` ; `None`
/// s'il ne bouge pas, ou si la piste d'arrivée d'un autre manque ou est
/// verrouillée.
pub(super) fn moved(
    flock: &Flock,
    scene: &Scene,
    lane: &Lane,
    pull: &Pull,
) -> Result<Option<Proposal>, Error> {
    let along: Vec<Placed> = flock.others.iter().flat_map(Party::guard).collect();
    let Some(led) = reach::moved(&flock.lead, lane, pull, &along)? else {
        return Ok(None);
    };
    let Op::Move { at, .. } = led.edit.op else {
        return Ok(None);
    };
    let delta = at.checked_sub(flock.lead.piece.span.start())?;
    let Some(rise) = rise(scene, &flock.lead, lane) else {
        return Ok(None);
    };
    let Preview::Clips { mut placed, .. } = led.preview else {
        return Ok(None);
    };
    let mut moves = vec![(flock.lead.piece.span.start(), led.edit.op)];
    let mut guard = led.edit.guard;
    for party in &flock.others {
        let Some(target) = shifted(scene, party, rise) else {
            return Ok(None);
        };
        let (start, op, shown) = follow(party, target, delta)?;
        moves.push((start, op));
        placed.extend(shown);
        guard.extend(party.guard());
    }
    moves.sort_by(|(a, _), (b, _)| ahead(*a, *b, delta));
    let ops = moves.into_iter().map(|(_, op)| op).collect();
    let preview = Preview::Clips {
        placed,
        emptied: Vec::new(),
    };
    let Edit { op, guard } = Edit::together(ops, guard);
    Ok(Some(reach::proposal(op, guard, preview)))
}

/// De combien de rangées la piste `lane` est sous celle du clip pris,
/// dans l'ordre où la fenêtre les montre (SV-442) ; `None` si l'une n'y
/// est pas.
fn rise(scene: &Scene, lead: &Party, lane: &Lane) -> Option<isize> {
    let rows = scene.rows();
    let rank = |track: &TrackId| rows.iter().position(|lane| lane.track_id == *track);
    let to = isize::try_from(rank(&lane.track_id)?).ok()?;
    let from = isize::try_from(rank(&lead.piece.track)?).ok()?;
    Some(to - from)
}

/// La piste à `rise` rangées de celle du clip pris de `party`, dans
/// l'ordre montré ; `None` si elle manque ou est verrouillée.
fn shifted<'s>(scene: &'s Scene, party: &Party, rise: isize) -> Option<&'s Lane> {
    let rows = scene.rows();
    let own = rows
        .iter()
        .position(|lane| lane.track_id == party.piece.track)?;
    let rank = own.checked_add_signed(rise)?;
    rows.get(rank).copied().filter(|lane| !lane.locked)
}

/// Le déplacement de `party` : son clip sur `target`, ses membres sur leurs
/// pistes, tous décalés de `delta` ; rendu avec le début d'où il part et
/// ce que l'aperçu en montre.
fn follow(
    party: &Party,
    target: &Lane,
    delta: Timecode,
) -> Result<(Timecode, Op, Vec<Placed>), Error> {
    let start = party.piece.span.start();
    let op = Op::Move {
        clip: party.piece.clip.clone(),
        track: target.track_id.clone(),
        at: start.checked_add(delta)?,
    };
    let mut placed = Vec::new();
    for clip in party.all() {
        let start = clip.span.start().checked_add(delta)?;
        let track = if clip.clip == party.piece.clip {
            target.track_id.clone()
        } else {
            clip.track.clone()
        };
        placed.push(Placed {
            track,
            clip: clip.clip.clone(),
            span: TimeRange::new(start, clip.span.duration())?,
        });
    }
    Ok((party.piece.span.start(), op, placed))
}

/// L'ordre de deux débuts pour un écart `delta` : le plus avancé dans son
/// sens d'abord.
fn ahead(a: Timecode, b: Timecode, delta: Timecode) -> Ordering {
    if delta > Timecode::ZERO {
        b.cmp(&a)
    } else {
        a.cmp(&b)
    }
}
