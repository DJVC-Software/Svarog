//! Un groupe de liens et la collection qui les tient : les groupes par
//! identifiant, et l'index inverse qui donne le groupe d'un clip.
//!
//! La collection garde seule ce qui se juge sans les pistes : au moins
//! deux membres par groupe, un clip dans un groupe au plus, un identifiant
//! par groupe, et l'index qui reflète les groupes. Ce qui demande les
//! pistes — chaque membre posé, chacun sur une piste différente — se juge
//! à la timeline, qui a l'index par identifiant ([`Links::check`]), et
//! avant d'écrire ([`Timeline::link`](crate::Timeline::link)).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{Error, LinkError};
use crate::ids::{ClipId, LinkGroupId, TrackId};
use crate::timeline::index::ClipIndex;
use crate::timeline::links::Left;
use crate::track::Track;

/// Des clips liés : une opération sur l'un — scission, déplacement,
/// rognage, glissement de la source — s'applique à tous, ou à aucun.
///
/// Au moins deux membres, chacun sur une piste différente ; un clip
/// n'appartient qu'à un groupe. Se construit par
/// [`Timeline::link`](crate::Timeline::link), se lit par
/// [`Timeline::link_of`](crate::Timeline::link_of), et s'écrit dans le
/// fichier tel quel : l'identifiant et les membres, par identifiant
/// croissant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LinkGroup {
    id: LinkGroupId,
    #[cfg_attr(feature = "schema", schemars(with = "crate::schema::Members"))]
    members: BTreeSet<ClipId>,
}

impl LinkGroup {
    pub(super) const fn new(id: LinkGroupId, members: BTreeSet<ClipId>) -> Self {
        Self { id, members }
    }

    /// Identifiant du groupe.
    #[must_use]
    pub const fn id(&self) -> LinkGroupId {
        self.id
    }

    /// Les membres, par identifiant croissant.
    #[must_use]
    pub const fn members(&self) -> &BTreeSet<ClipId> {
        &self.members
    }
}

/// Les groupes de liens de la timeline, et le groupe de chaque clip lié.
///
/// L'index inverse ne s'écrit pas : il se déduit des groupes, et écrit à
/// part il pourrait les contredire. Sérialisés comme la liste des groupes
/// par identifiant croissant, relus par [`Links::insert`]
/// (`links/serialize.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<LinkGroup>", into = "Vec<LinkGroup>")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub(crate) struct Links {
    groups: BTreeMap<LinkGroupId, LinkGroup>,
    by_clip: BTreeMap<ClipId, LinkGroupId>,
}

impl Links {
    /// Note `group` et ses membres.
    ///
    /// # Errors
    ///
    /// [`LinkError::TooFewMembers`] sous deux membres ;
    /// [`LinkError::DuplicateLinkGroup`] si un groupe porte déjà cet
    /// identifiant ; [`LinkError::AlreadyLinked`] si un membre est déjà
    /// dans un groupe. Rien n'est écrit sur refus.
    pub(crate) fn insert(&mut self, group: LinkGroup) -> Result<(), Error> {
        if group.members.len() < 2 {
            return Err(LinkError::TooFewMembers {
                found: group.members.len(),
            }
            .into());
        }
        if self.groups.contains_key(&group.id) {
            return Err(LinkError::DuplicateLinkGroup { id: group.id }.into());
        }
        for &clip in &group.members {
            if let Some(&taken) = self.by_clip.get(&clip) {
                return Err(LinkError::AlreadyLinked { clip, group: taken }.into());
            }
        }
        for &clip in &group.members {
            self.by_clip.insert(clip, group.id);
        }
        self.groups.insert(group.id, group);
        Ok(())
    }

    /// `clip` quitte son groupe, s'il en a un, et rend le groupe quitté,
    /// gardé ou dissous : un groupe réduit à un membre se dissout, un clip
    /// seul n'ayant rien à suivre.
    pub(crate) fn leave(&mut self, clip: ClipId) -> Option<Left> {
        let id = self.by_clip.remove(&clip)?;
        // `by_clip` est écrit avec `groups`, par les seules écritures de ce
        // module : l'entrée désigne un groupe présent, sauf si l'état a été
        // écrit hors d'elles, ce que `check` dit.
        let remaining = self.groups.get_mut(&id).map_or(0, |group| {
            group.members.remove(&clip);
            group.members.len()
        });
        if remaining >= 2 {
            return Some(Left::Kept(id));
        }
        self.dissolve(id);
        Some(Left::Dissolved(id))
    }

    /// Dissout le groupe `id`, s'il y en a un : ses membres ne suivent
    /// plus rien. Ce que [`Links::leave`] fait d'un groupe réduit à un
    /// membre, et la réparation d'un groupe qui nomme un clip absent ou
    /// deux membres sur une piste : le lien ne dit pas lequel garder.
    pub(crate) fn dissolve(&mut self, id: LinkGroupId) {
        if let Some(group) = self.groups.remove(&id) {
            for clip in &group.members {
                self.by_clip.remove(clip);
            }
        }
    }

    /// Le groupe qui porte `clip`, s'il y en a un.
    pub(crate) fn group_of(&self, clip: ClipId) -> Option<&LinkGroup> {
        self.by_clip.get(&clip).and_then(|id| self.groups.get(id))
    }

    /// Les groupes, par identifiant croissant.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &LinkGroup> {
        self.groups.values()
    }

    /// Le même ordre que [`Links::iter`], la collection consommée.
    pub(crate) fn into_sorted(self) -> impl Iterator<Item = LinkGroup> {
        self.groups.into_values()
    }

    /// Chaque clip de `track`, qui quitte la timeline, quitte son groupe.
    pub(crate) fn forget_track(&mut self, track: &Track) {
        for clip in track.clips().values() {
            self.leave(clip.id);
        }
    }

    /// Chaque groupe a au moins deux membres, tous posés, chacun sur une
    /// piste différente, et l'index inverse reflète les groupes : ce que
    /// les écritures gardent pas à pas, prouvé sur l'état entier.
    ///
    /// # Errors
    ///
    /// La première faute, groupe par groupe par identifiant croissant :
    /// [`LinkError::TooFewMembers`], [`Error::UnknownClip`] nommant un
    /// membre que l'index ne place pas, [`LinkError::SameTrackLink`],
    /// [`LinkError::LinkIndexMismatch`] nommant un membre que l'index
    /// inverse ne lie pas à son groupe ; puis la première entrée de
    /// l'index inverse, par clip croissant, qui ne désigne aucun groupe qui
    /// la porte.
    pub(crate) fn check(&self, index: &ClipIndex) -> Result<(), Error> {
        for group in self.groups.values() {
            check_group(group, index)?;
            for &clip in &group.members {
                if self.by_clip.get(&clip) != Some(&group.id) {
                    return Err(LinkError::LinkIndexMismatch { clip }.into());
                }
            }
        }
        for (&clip, id) in &self.by_clip {
            let linked = self
                .groups
                .get(id)
                .is_some_and(|group| group.members.contains(&clip));
            if !linked {
                return Err(LinkError::LinkIndexMismatch { clip }.into());
            }
        }
        Ok(())
    }
}

/// Au moins deux membres, tous posés, chacun sur une piste différente.
///
/// # Errors
///
/// [`LinkError::TooFewMembers`], [`Error::UnknownClip`],
/// [`LinkError::SameTrackLink`], dans cet ordre.
fn check_group(group: &LinkGroup, index: &ClipIndex) -> Result<(), Error> {
    if group.members.len() < 2 {
        return Err(LinkError::TooFewMembers {
            found: group.members.len(),
        }
        .into());
    }
    let mut tracks: BTreeMap<TrackId, ClipId> = BTreeMap::new();
    for &clip in &group.members {
        let placement = index.get(clip).ok_or(Error::UnknownClip { clip })?;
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
    Ok(())
}

#[cfg(test)]
mod tests;
