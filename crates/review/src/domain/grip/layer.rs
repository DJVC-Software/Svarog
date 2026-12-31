//! Ce qu'un glissé propose pour un calque (SV-351) : un `update` de son
//! intervalle, entier, sur sa piste, et l'aperçu qui le montre.
//!
//! **Comme un clip, sans membre ni autre piste.** Le corps déplace le
//! calque, aimanté par ses deux bords ; un bord le rogne, aimanté par lui
//! seul. Les cibles de l'aimant sont les bords des autres calques de sa
//! piste, et la tête de lecture (`reach.rs`).
//!
//! **Le bord d'arrivée passe à la trame**, et non l'écart comme pour un
//! clip : `update` écrit l'intervalle en absolu, et le serveur juge ses
//! deux bornes sur la grille (`Timeline::replace_layer`). La borne qui
//! reste au rognage, et la longueur au déplacement, y passent aussi : un
//! projet écrit avant SV-266, que le serveur ouvre, peut porter un calque
//! hors trame, que chaque geste ferait sinon refuser en `off_frame`.
//!
//! **Un rognage qui ne laisserait rien ne propose rien.** Un clip part tel
//! que le geste le demande, son écart relatif jugé par le serveur ; un
//! intervalle vide, lui, ne s'écrit pas, et le serveur le refuserait avant
//! toute écriture (`empty_range`) : l'aperçu ne montre alors que la scène,
//! et le relâchement n'envoie rien.

use std::iter;

use svarog_timeline::{Edge, Error, TimeRange, Timecode};

use super::reach::{Proposal, Pull};
use crate::domain::edit::{LayerChange, Placed, Preview, update};
use crate::domain::scene::Lane;

/// Ce que propose le glissé du calque `placed` sur sa piste `lane` : par
/// son corps, sans `edge`, ou par cette borne ; `None` s'il le laisse où
/// il est, ou n'en laisse rien.
pub(super) fn pulled(
    placed: &Placed,
    edge: Option<Edge>,
    lane: &Lane,
    pull: &Pull,
) -> Result<Option<Proposal>, Error> {
    let span = match edge {
        None => slid(placed, lane, pull)?,
        Some(edge) => cropped(placed, edge, lane, pull)?,
    };
    Ok(span
        .filter(|span| *span != placed.span)
        .map(|span| proposal(placed, span)))
}

/// Le calque déplacé de l'écart, son début ou sa fin aimantés, sa longueur
/// sur la trame la plus proche.
fn slid(placed: &Placed, lane: &Lane, pull: &Pull) -> Result<Option<TimeRange>, Error> {
    let length = pull.magnet.snap(placed.span.duration(), &[])?;
    let mut targets = Vec::new();
    for edge in edges(placed, lane, pull) {
        targets.extend([edge, edge.checked_sub(length)?]);
    }
    let raw = placed.span.start().checked_add(pull.shift)?;
    let at = pull.magnet.snap(raw, &targets)?;
    Ok(Some(TimeRange::new(at, length)?))
}

/// Le calque dont la borne `edge` a suivi l'écart, aimantée, l'autre sur
/// la trame la plus proche ; `None` s'il n'en reste rien.
fn cropped(
    placed: &Placed,
    edge: Edge,
    lane: &Lane,
    pull: &Pull,
) -> Result<Option<TimeRange>, Error> {
    let span = placed.span;
    let from = match edge {
        Edge::In => span.start(),
        Edge::Out => span.end(),
    };
    let targets: Vec<Timecode> = edges(placed, lane, pull).collect();
    let to = pull.magnet.snap(from.checked_add(pull.shift)?, &targets)?;
    let (start, end) = match edge {
        Edge::In => (to, pull.magnet.snap(span.end(), &[])?),
        Edge::Out => (pull.magnet.snap(span.start(), &[])?, to),
    };
    if end <= start {
        return Ok(None);
    }
    Ok(Some(TimeRange::new(start, end.checked_sub(start)?)?))
}

/// L'`update` qui pose le calque `placed` sur `span`, gardé sur sa place,
/// et l'aperçu qui l'y montre.
fn proposal(placed: &Placed, span: TimeRange) -> Proposal {
    let moved = Placed {
        span,
        ..placed.clone()
    };
    let change = LayerChange::Range(span);
    Proposal {
        edit: update(&placed.clip, change, vec![placed.clone()]),
        preview: Preview::Clips {
            placed: vec![moved],
            emptied: Vec::new(),
        },
    }
}

/// Les bords des autres calques de `lane`, la tête de lecture et les
/// temps forts.
fn edges<'a>(
    placed: &'a Placed,
    lane: &'a Lane,
    pull: &'a Pull,
) -> impl Iterator<Item = Timecode> + 'a {
    lane.layers
        .items()
        .iter()
        .filter(|block| block.id != placed.clip)
        .flat_map(|block| [block.span.start(), block.span.end()])
        .chain(iter::once(pull.playhead))
        .chain(pull.beats.iter().copied())
}
