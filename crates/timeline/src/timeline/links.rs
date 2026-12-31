//! Lier des clips : un clip vidéo et son audio se manipulent comme une
//! unité tant qu'on ne les délie pas.
//!
//! Un groupe ([`LinkGroup`]) nomme ses membres par identifiant ; la
//! timeline le porte avec les pistes, et un index inverse donne le groupe
//! d'un clip en O(log n) (`group`). Une opération sur un membre —
//! [`Timeline::split`], [`Timeline::move_clip`], [`Timeline::trim`],
//! [`Timeline::slip`] — s'applique à tous au même instant ou du même
//! écart, et d'un bloc : chaque membre est jugé sur l'état d'avant, rien
//! n'est écrit tant qu'un seul refuse, et les membres étant chacun sur sa
//! piste, l'écriture de l'un ne change rien à ce que l'autre a jugé. Le
//! refus d'un autre membre que le clip nommé arrive dans
//! [`LinkError::LinkFailed`], qui le nomme (`propagated`). Les moitiés
//! droites d'une scission forment un groupe neuf.
//! [`Timeline::slide`] et [`Timeline::insert`] ne se propagent pas : le
//! premier étend et rogne deux voisins que le lien ne nomme pas, le
//! second pose un clip qui n'est encore lié à rien ; un membre glissé
//! entre ses voisins garde son lien, désynchronisé. Activer, désactiver
//! ou changer la vitesse d'un clip (`playback`) ne se propagent pas non
//! plus : le lien tient des places, non une façon de jouer, et un membre
//! ralenti garde son lien, sa fin désynchronisée. Un clip qui quitte la
//! timeline — [`Timeline::remove_clip`], [`Timeline::ripple_delete`],
//! [`Timeline::lift`], [`Timeline::extract`], [`Timeline::overwrite`]
//! s'ils le recouvrent en entier, [`Timeline::remove_track`] — quitte son
//! groupe, qui se dissout s'il n'en reste qu'un. Le verrou d'une piste ne
//! retient ni le lien ni le délien, qui n'écrivent rien sur la piste ;
//! il retient la propagation, comme l'opération elle-même. La propriété —
//! après toute séquence, chaque membre d'un groupe est posé, sur une
//! piste à lui, et les invariants passent — se tient sous `proptest`
//! (`property`).

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, LinkError};
use crate::ids::{ClipId, LinkGroupId, TrackId};
use crate::timeline::Timeline;

pub use self::group::LinkGroup;
pub(crate) use self::group::Links;

mod group;
#[cfg(test)]
mod property;
mod serialize;
#[cfg(test)]
mod tests;

/// Ce qu'un clip a quitté ([`Links::leave`]) : son groupe, et si le
/// groupe lui a survécu. La réparation rapporte un groupe dissous derrière
/// un clip retiré ; les opérations n'en font rien de plus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Left {
    /// Le groupe garde au moins deux membres.
    Kept(LinkGroupId),
    /// Réduit à un membre, le groupe s'est dissous : un clip seul n'a rien
    /// à suivre.
    Dissolved(LinkGroupId),
}

impl Timeline {
    /// Lie `clips` en un groupe neuf et rend son identifiant, tiré du
    /// générateur de la timeline. Un identifiant répété compte pour un
    /// membre.
    ///
    /// # Errors
    ///
    /// [`LinkError::TooFewMembers`] sous deux clips distincts ;
    /// [`Error::UnknownClip`] si l'un n'est posé sur aucune piste ;
    /// [`LinkError::AlreadyLinked`] si l'un est déjà dans un groupe ;
    /// [`LinkError::SameTrackLink`] si deux sont sur la même piste ;
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants. Rien n'est
    /// écrit sur refus.
    pub fn link(&mut self, clips: &[ClipId]) -> Result<LinkGroupId, Error> {
        let members: BTreeSet<ClipId> = clips.iter().copied().collect();
        if members.len() < 2 {
            return Err(LinkError::TooFewMembers {
                found: members.len(),
            }
            .into());
        }
        let mut tracks: BTreeMap<TrackId, ClipId> = BTreeMap::new();
        for &clip in &members {
            let placement = self.index.get(clip).ok_or(Error::UnknownClip { clip })?;
            if let Some(group) = self.links.group_of(clip) {
                return Err(LinkError::AlreadyLinked {
                    clip,
                    group: group.id(),
                }
                .into());
            }
            if let Some(&a) = tracks.get(&placement.track) {
                return Err(LinkError::SameTrackLink {
                    track: placement.track,
                    a,
                    b: clip,
                }
                .into());
            }
            tracks.insert(placement.track, clip);
        }
        let id = self.ids.fresh()?;
        self.links.insert(LinkGroup::new(id, members))?;
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(id)
    }

    /// `clip` quitte son groupe. Un groupe réduit à un membre se dissout :
    /// un clip seul n'a rien à suivre.
    ///
    /// # Errors
    ///
    /// [`LinkError::NotLinked`] si aucun groupe ne porte `clip`.
    pub fn unlink(&mut self, clip: ClipId) -> Result<(), Error> {
        self.links
            .leave(clip)
            .ok_or(LinkError::NotLinked { clip })?;
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Le groupe qui porte `clip`, s'il y en a un.
    #[must_use]
    pub fn link_of(&self, clip: ClipId) -> Option<&LinkGroup> {
        self.links.group_of(clip)
    }

    /// Les groupes de liens, par identifiant croissant.
    pub fn link_groups(&self) -> impl Iterator<Item = &LinkGroup> {
        self.links.iter()
    }

    /// Les clips qu'une opération sur `clip` touche : les membres de son
    /// groupe, par identifiant croissant, ou lui seul.
    pub(super) fn members_of(&self, clip: ClipId) -> Vec<ClipId> {
        self.links.group_of(clip).map_or_else(
            || vec![clip],
            |group| group.members().iter().copied().collect(),
        )
    }

    /// Lie `clips` — les moitiés droites d'une scission propagée — en un
    /// groupe neuf, sans rien juger : elles viennent d'être posées, chacune
    /// sur la piste de sa moitié gauche, et n'appartiennent à rien.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants.
    pub(super) fn link_halves(&mut self, clips: BTreeSet<ClipId>) -> Result<(), Error> {
        let id = self.ids.fresh()?;
        self.links.insert(LinkGroup::new(id, clips))
    }
}

/// Ce qu'une opération sur `named` rend du jugement de `member` : tel
/// quel pour `named`, que l'appelant a désigné, lié ou non ; pour un autre
/// membre, [`LinkError::LinkFailed`], qui le nomme — son refus ne le fait
/// pas toujours ([`Error::EmptyRange`], [`Error::Overflow`],
/// [`Error::TransitionTooLong`]).
pub(super) fn propagated<T>(
    named: ClipId,
    member: ClipId,
    judged: Result<T, Error>,
) -> Result<T, Error> {
    if member == named {
        return judged;
    }
    judged.map_err(|source| {
        LinkError::LinkFailed {
            member,
            source: Box::new(source),
        }
        .into()
    })
}
