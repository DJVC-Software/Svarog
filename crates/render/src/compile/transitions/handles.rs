//! Ce qu'un fondu coûte en source aux deux clips de sa coupe, et ce qui
//! le refuse quand l'un des deux ne l'a pas.
//!
//! **Les poignées se lisent de l'emprise, elles ne se recalculent pas.**
//! Le domaine écrit la convention une fois
//! ([`Transition::footprint`](svarog_timeline::Transition::footprint)) ;
//! repasser ici par `D × 1/2` la réécrirait dans un adaptateur, et les
//! deux écritures finiraient par diverger. L'export OTIO fait déjà le bon
//! geste (`project/src/otio/track.rs`, `before`/`after` dérivés de
//! l'emprise), et c'est mesurable sur le papier : une emprise rendue
//! asymétrique dans le domaine — `[C − D/4, C + 3D/4)` — laisserait un
//! `D/2` réclamer trop à gauche et pas assez à droite, c'est-à-dire
//! exactement le fondu perdu en silence que
//! [`Error::TransitionWithoutHandle`] existe pour empêcher.
//!
//! Le sortant est le clip de la pièce qui précède la coupe, l'entrant
//! celui de la pièce qui y commence : ce sont les deux branches que
//! `xfade` recevra, et non ce que le domaine appellerait les clips de la
//! coupe. Un trou n'a pas de source à étendre — `gap.rs` allonge
//! simplement son noir —, rien ne lui manque.

use svarog_media::MediaIndex;
use svarog_timeline::{Clip, TimeRange, Timecode};

use crate::domain::{Error, Handle};

use super::super::speed::Speed;
use super::super::{overflow, track};
use super::Planning;

/// Les deux poignées d'un fondu, lues de son emprise.
///
/// Elles ne sont égales que parce que la convention du domaine est
/// centrée ; rien ici ne le suppose.
#[derive(Debug, Clone, Copy)]
pub(in crate::compile) struct Handles {
    /// `C − reach.start()` : ce que l'entrant donne avant son point
    /// d'entrée.
    pub(in crate::compile) head: Timecode,
    /// `reach.end() − C` : ce que le sortant donne après son point de
    /// sortie.
    pub(in crate::compile) tail: Timecode,
}

/// Les poignées que `reach` réclame de part et d'autre de `cut`.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si une différence sort de l'étendue de
/// [`Timecode`].
pub(in crate::compile) fn handles(reach: TimeRange, cut: Timecode) -> Result<Handles, Error> {
    Ok(Handles {
        head: cut.checked_sub(reach.start()).map_err(overflow)?,
        tail: reach.end().checked_sub(cut).map_err(overflow)?,
    })
}

/// Le côté dont la poignée manque et ce qui lui manque, ou `None` si les
/// deux clips l'ont.
///
/// La **queue** est jugée la première : c'est la direction qu'aucune
/// sonde de durée ne voit, et c'est donc elle qu'il faut nommer quand les
/// deux manquent.
///
/// # Errors
///
/// [`Error::UnknownMedia`] si l'index ne connaît pas le média du sortant ;
/// [`Error::SpeedOutOfRange`] d'un clip hors de `[1/4, 4]` ;
/// [`Error::TimeOverflow`] si un calcul déborde.
pub(super) fn without_handle(
    track: &svarog_timeline::Track,
    planning: &Planning<'_>,
    rank: usize,
    handles: Handles,
) -> Result<Option<(Handle, Timecode)>, Error> {
    let outgoing = rank
        .checked_sub(1)
        .and_then(|before| clip_of(track, planning, before));
    let tail = match outgoing {
        Some(clip) => short(clip, room_after(clip, planning.media)?, handles.tail)?,
        None => None,
    };
    let head = match clip_of(track, planning, rank) {
        Some(clip) => short(clip, clip.source.start(), handles.head)?,
        None => None,
    };
    Ok(tail
        .map(|missing| (Handle::Tail, missing))
        .or_else(|| head.map(|missing| (Handle::Head, missing))))
}

/// Le clip que `track` joue sur la pièce de rang `rank`, s'il y en a un.
fn clip_of<'a>(
    track: &'a svarog_timeline::Track,
    planning: &Planning<'_>,
    rank: usize,
) -> Option<&'a Clip> {
    let piece = planning.pieces.get(rank)?;
    track::clip_at(track, piece.start())
}

/// Ce qui reste du média de `clip` au-delà de son point de sortie.
fn room_after(clip: &Clip, media: &MediaIndex) -> Result<Timecode, Error> {
    let known = media
        .media_ref(clip.media)
        .ok_or(Error::UnknownMedia { id: clip.media })?;
    known
        .duration
        .checked_sub(clip.source.end())
        .map_err(overflow)
}

/// Ce qui manque à `room` pour offrir `handle` de piste à la vitesse de
/// `clip` : `None` s'il y en a assez.
fn short(clip: &Clip, room: Timecode, handle: Timecode) -> Result<Option<Timecode>, Error> {
    let needed = Speed::new(clip.speed)?.source(handle)?;
    if needed <= room {
        return Ok(None);
    }
    Ok(Some(needed.checked_sub(room).map_err(overflow)?))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_handles_come_from_the_footprint_not_from_half_the_duration() -> TestResult {
        // Une emprise **asymétrique** — que la convention du domaine ne
        // produit pas aujourd'hui, et c'est tout l'intérêt : elle
        // distingue une lecture d'un recalcul. `D = 1 s` posé en
        // `[C − 1/4, C + 3/4)` réclame un quart en tête et trois quarts
        // en queue ; un `D × 1/2` réclamerait une demi-seconde des deux
        // côtés — trop à gauche, pas assez à droite —, et le fondu se
        // perdrait en silence du côté où il manque.
        let cut = Timecode::new(2, 1)?;
        let lopsided = TimeRange::new(Timecode::new(7, 4)?, Timecode::new(1, 1)?)?;
        let read = handles(lopsided, cut)?;
        assert_eq!(read.head, Timecode::new(1, 4)?);
        assert_eq!(read.tail, Timecode::new(3, 4)?);
        // Sur l'emprise centrée que le domaine écrit aujourd'hui, les
        // deux sont égales — sans que rien ici ne le suppose.
        let centred = TimeRange::new(Timecode::new(7, 4)?, Timecode::new(1, 2)?)?;
        let read = handles(centred, cut)?;
        assert_eq!(read.head, read.tail);
        assert_eq!(read.head, Timecode::new(1, 4)?);
        Ok(())
    }

    #[test]
    fn a_handle_beyond_the_type_is_an_overflow() -> TestResult {
        // `checked_sub` plutôt qu'une soustraction nue : une emprise aux
        // bornes de `Timecode` ne doit pas paniquer.
        let cut = Timecode::new(i64::MIN, 1)?;
        let reach = TimeRange::new(Timecode::new(i64::MAX - 1, 1)?, Timecode::new(1, 1)?)?;
        let refused = handles(reach, cut);
        assert!(
            matches!(refused, Err(Error::TimeOverflow { .. })),
            "{refused:?}"
        );
        Ok(())
    }
}
