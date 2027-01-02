//! Ce que chaque geste propose pour un écart donné : l'opération, et
//! l'aperçu qui la montre.
//!
//! **Les cibles de l'aimant** sont les bords des autres clips de la piste
//! où le geste se pose, et la tête de lecture. Ni la pièce ni ses membres
//! n'en sont : ils bougent avec le geste. Un clip déplacé s'aimante par
//! ses deux bords — son début sur une cible, ou sa fin, ce qui pose son
//! début une durée avant la cible —, un bord rogné par lui seul.
//!
//! **Un rognage part tel que le geste le demande.** Une borne tirée
//! jusqu'à l'autre, ou au-delà, sur la pièce ou sur un membre que le
//! serveur rogne du même écart, ne laisse rien de ce clip : l'aperçu ne le
//! montre plus, et le relâchement propose l'écart quand même, que le
//! serveur juge et refuse, refus montré mot pour mot. Retenir l'écart à
//! une trame de l'autre borne serait la règle du domaine réécrite ici, et
//! écrirait un clip d'une trame que le geste ne demandait pas. Le reste —
//! un voisin qui bloque, une source trop courte — est au jugement du
//! serveur de même.
//!
//! **L'écart d'un rognage passe à la trame**, et non la seule borne
//! d'arrivée : le domaine juge l'écart sur la grille (`off_frame`). D'un
//! bord hors trame, que porte un projet ouvert malgré ses violations,
//! l'écart jusqu'à une trame n'en est pas une ; posé sur la trame la plus
//! proche, il déplace le bord là où le serveur le mettra, hors trame comme
//! il était.
//!
//! **Un fondu dure un nombre pair de trames, deux au moins.** L'écart
//! depuis la coupe en donne la moitié, posée sur la trame la plus proche :
//! l'emprise, à cheval sur la coupe, tombe alors sur la grille des
//! trames, et un mélange plus court qu'une trame, que le serveur pose et
//! que le rendu refuse, n'est jamais proposé.

use std::cmp::Ordering;
use std::iter;
use std::sync::Arc;

use svarog_timeline::{Edge, Error, FrameRate, TimeRange, Timecode, Transition};

use crate::domain::edit::{Cut, Edit, Op, Party, Placed, Preview};
use crate::domain::scene::Lane;
use crate::domain::snap::Magnet;

/// Ce que l'appui fixe, et l'écart du pointeur depuis lui.
#[derive(Debug)]
pub(super) struct Pull {
    /// L'écart du pointeur depuis l'appui, en temps, vers la fin si
    /// positif.
    pub(super) shift: Timecode,
    /// L'aimant de la vue de l'appui.
    pub(super) magnet: Magnet,
    /// La tête de lecture, cible de l'aimant.
    pub(super) playhead: Timecode,
    /// Les temps forts des musiques, cibles de l'aimant (SV-432).
    pub(super) beats: Arc<[Timecode]>,
    /// La durée d'une trame du projet.
    pub(super) frame: Timecode,
    /// La cadence du projet, qui compte les trames d'un écart (SV-482).
    pub(super) rate: FrameRate,
}

/// Ce qu'un écart propose : l'opération, et l'aperçu qui la montre.
#[derive(Debug)]
pub(super) struct Proposal {
    pub(super) edit: Edit,
    pub(super) preview: Preview,
}

/// Le déplacement de la pièce sur la piste `lane`, ses membres du même
/// écart chacun sur la sienne ; `None` s'il la laisse où elle est. Les
/// clips `along`, qu'une sélection déplace avec elle (SV-404), ne
/// l'aimantent pas plus que ses membres.
pub(super) fn moved(
    party: &Party,
    lane: &Lane,
    pull: &Pull,
    along: &[Placed],
) -> Result<Option<Proposal>, Error> {
    let piece = &party.piece;
    let length = piece.span.duration();
    let mut targets = Vec::new();
    for edge in edges(party, lane, pull, along) {
        targets.extend([edge, edge.checked_sub(length)?]);
    }
    let raw = piece.span.start().checked_add(pull.shift)?;
    let at = pull.magnet.snap(raw, &targets)?;
    let delta = at.checked_sub(piece.span.start())?;
    if delta == Timecode::ZERO && lane.track_id == piece.track {
        return Ok(None);
    }
    let landed = Placed {
        track: lane.track_id.clone(),
        clip: piece.clip.clone(),
        span: TimeRange::new(at, length)?,
    };
    let mut placed = vec![landed];
    for member in &party.members {
        let start = member.span.start().checked_add(delta)?;
        let span = TimeRange::new(start, member.span.duration())?;
        placed.push(Placed {
            span,
            ..member.clone()
        });
    }
    let op = Op::Move {
        clip: piece.clip.clone(),
        track: lane.track_id.clone(),
        at,
    };
    let preview = Preview::Clips {
        placed,
        emptied: Vec::new(),
    };
    Ok(Some(proposal(op, party.guard(), preview)))
}

/// Le rognage de la borne `edge` de la pièce, et de la même borne de ses
/// membres, sur sa piste `lane` ; `None` si la borne reste où elle est.
pub(super) fn trimmed(
    party: &Party,
    edge: Edge,
    lane: &Lane,
    pull: &Pull,
) -> Result<Option<Proposal>, Error> {
    let span = party.piece.span;
    let from = match edge {
        Edge::In => span.start(),
        Edge::Out => span.end(),
    };
    let targets: Vec<Timecode> = edges(party, lane, pull, &[]).collect();
    let to = pull.magnet.snap(from.checked_add(pull.shift)?, &targets)?;
    // L'aimant sans cible pose l'écart sur la trame la plus proche.
    let delta = pull.magnet.snap(to.checked_sub(from)?, &[])?;
    if delta == Timecode::ZERO {
        return Ok(None);
    }
    let (mut placed, mut emptied) = (Vec::new(), Vec::new());
    for clip in party.all() {
        match trim(clip.span, edge, delta)? {
            Some(span) => placed.push(Placed {
                span,
                ..clip.clone()
            }),
            None => emptied.push(clip.clip.clone()),
        }
    }
    let op = Op::Trim {
        clip: party.piece.clip.clone(),
        edge,
        delta,
        seen: party.seen.clone(),
    };
    let preview = Preview::Clips { placed, emptied };
    Ok(Some(proposal(op, party.guard(), preview)))
}

/// Le fondu sur la coupe `cut`, d'une demi-durée égale à l'écart posé sur
/// sa trame la plus proche, une trame au moins ; `None` sans écart.
pub(super) fn faded(cut: &Cut, pull: &Pull) -> Result<Option<Proposal>, Error> {
    let reach = match pull.shift.cmp(&Timecode::ZERO) {
        Ordering::Equal => return Ok(None),
        Ordering::Less => Timecode::ZERO.checked_sub(pull.shift)?,
        Ordering::Greater => pull.shift,
    };
    // La moitié se compte depuis la coupe comme un instant depuis zéro :
    // l'aimant sans cible la pose sur la trame la plus proche.
    let half = pull.magnet.snap(reach, &[])?.max(pull.frame);
    let duration = half.checked_mul(2)?;
    let fade = Transition {
        kind: cut.kind.clone(),
        duration,
    };
    let preview = Preview::Fade {
        track: cut.track.clone(),
        at: cut.at,
        footprint: fade.footprint(cut.at)?,
    };
    let op = Op::Fade {
        track: cut.track.clone(),
        at: cut.at,
        duration,
        kind: cut.kind.clone(),
    };
    let guard = vec![cut.outgoing.clone(), cut.incoming.clone()];
    Ok(Some(proposal(op, guard, preview)))
}

/// L'opération `op` sous la garde `guard`, et son aperçu.
pub(super) fn proposal(op: Op, guard: Vec<Placed>, preview: Preview) -> Proposal {
    Proposal {
        edit: Edit { op, guard },
        preview,
    }
}

/// Les bords des clips de `lane` qui ne sont ni la pièce, ni un membre, ni
/// l'un de `along`, la tête de lecture et les temps forts.
pub(super) fn edges<'a>(
    party: &'a Party,
    lane: &'a Lane,
    pull: &'a Pull,
    along: &'a [Placed],
) -> impl Iterator<Item = Timecode> + 'a {
    lane.clips
        .items()
        .iter()
        .filter(move |block| {
            party
                .all()
                .chain(along)
                .all(|placed| placed.clip != block.id)
        })
        .flat_map(|block| [block.span.start(), block.span.end()])
        .chain(iter::once(pull.playhead))
        .chain(pull.beats.iter().copied())
}

/// `span` dont la borne `edge` s'est déplacée de `delta` ; `None` si elle
/// a atteint ou passé l'autre, et qu'il ne reste rien à montrer.
pub(super) fn trim(
    span: TimeRange,
    edge: Edge,
    delta: Timecode,
) -> Result<Option<TimeRange>, Error> {
    let (start, duration) = match edge {
        Edge::In => (
            span.start().checked_add(delta)?,
            span.duration().checked_sub(delta)?,
        ),
        Edge::Out => (span.start(), span.duration().checked_add(delta)?),
    };
    match TimeRange::new(start, duration) {
        Ok(span) => Ok(Some(span)),
        Err(Error::EmptyRange { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}
