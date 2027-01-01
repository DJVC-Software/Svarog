//! Imbriquer des clips en un bloc (SV-525, ADR 0023) : le plan, puis la
//! pose ; le désimbriquement est dans `unnest.rs`.
//!
//! **Deux temps, parce que le bloc cite un média.** Le plan
//! ([`Timeline::nest_plan`]) juge la sélection et rend le contenu du bloc
//! sans rien écrire ; l'appelant le garde dans la médiathèque, sous un
//! identifiant neuf, puis pose le bloc ([`Timeline::nest`]), qui rejoue le
//! plan et refuse s'il a changé. La médiathèque n'est pas du domaine : ce
//! crate ne sait pas où le contenu est gardé, seulement qu'il l'est.
//!
//! **Où va le bloc** : sur la plus basse des pistes vidéo de la sélection,
//! à l'instant du premier clip choisi, là où Premiere pose une séquence
//! imbriquée. Ce qui y occupe sa place sans être choisi refuse la pose
//! ([`Error::Overlap`]) : le bloc ne recouvre rien.

use std::collections::BTreeSet;

use crate::clip::Clip;
use crate::error::{Error, NestError};
use crate::ids::{ClipId, IdGen, TrackId};
use crate::media_ref::MediaRef;
use crate::nest::Nest;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::{Timeline, TimelineSettings};
use crate::track::{Track, TrackKind};

#[cfg(test)]
mod tests;
mod unnest;

/// Ce qu'imbriquer une sélection fera : le contenu du bloc, et où il se
/// pose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nesting {
    clips: BTreeSet<ClipId>,
    nest: Nest,
    track: TrackId,
    at: Timecode,
}

impl Nesting {
    /// Le contenu du bloc, à garder dans la médiathèque avant la pose.
    #[must_use]
    pub const fn nest(&self) -> &Nest {
        &self.nest
    }

    /// La piste où le bloc se pose, et son instant.
    #[must_use]
    pub const fn place(&self) -> (TrackId, Timecode) {
        (self.track, self.at)
    }
}

impl Timeline {
    /// Le plan du bloc que `clips` formeraient, sans rien écrire.
    ///
    /// # Errors
    ///
    /// [`NestError::Empty`] sans clip ; [`Error::UnknownClip`],
    /// [`Error::TrackLocked`] pour un clip qui n'est pas posé ou que sa
    /// piste protège ; [`NestError::WrongKind`] pour un clip d'une piste
    /// ni vidéo ni son ; [`NestError::Transition`] pour une transition sur
    /// une coupe d'un clip choisi ; [`NestError::SplitsLink`] pour un
    /// groupe de liens coupé ; [`NestError::NoPicture`] sans clip vidéo ;
    /// [`Error::Overlap`] si un clip non choisi occupe la place du bloc.
    pub fn nest_plan(&self, clips: &[ClipId]) -> Result<Nesting, Error> {
        let chosen: BTreeSet<ClipId> = clips.iter().copied().collect();
        let mut at: Option<Timecode> = None;
        for clip in &chosen {
            let start = self.nestable(*clip, &chosen)?;
            at = Some(at.map_or(start, |at| at.min(start)));
        }
        let at = at.ok_or(NestError::Empty)?;
        let track = self
            .tracks
            .iter()
            .filter(|track| track.kind() == TrackKind::Video)
            .find(|track| track.clips().values().any(|clip| chosen.contains(&clip.id)))
            .ok_or(NestError::NoPicture)?
            .id();
        let nest = Nest::new(self.contents(&chosen, at)?)?;
        let plan = Nesting {
            clips: chosen,
            nest,
            track,
            at,
        };
        self.check_room(&plan)?;
        Ok(plan)
    }

    /// Pose le bloc de `plan`, qui cite `media` : les clips choisis
    /// quittent leurs pistes, leurs groupes de liens avec eux, et le bloc
    /// prend leur place. Rend l'identifiant du bloc.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::nest_plan`] ; [`NestError::Stale`] si le plan
    /// n'est plus celui de la timeline ; [`Error::SourceExhausted`] si
    /// `media` dure moins que le contenu. Rien n'est écrit sur refus.
    pub fn nest(&mut self, plan: &Nesting, media: &MediaRef) -> Result<ClipId, Error> {
        let chosen: Vec<ClipId> = plan.clips.iter().copied().collect();
        if self.nest_plan(&chosen)? != *plan {
            return Err(NestError::Stale.into());
        }
        let whole = TimeRange::new(Timecode::ZERO, plan.nest.duration())?;
        let block = Clip::new(self.fresh()?, media, whole, plan.at)?;
        let id = block.id;
        let before = self.snapshot_all();
        for clip in &chosen {
            self.remove_clip(*clip);
        }
        if let Err(refused) = self.add_clip(plan.track, block) {
            self.restore(&before)?;
            return Err(refused);
        }
        Ok(id)
    }

    /// Le début du clip `clip` de la sélection `chosen`, s'il peut entrer
    /// dans un bloc.
    fn nestable(&self, clip: ClipId, chosen: &BTreeSet<ClipId>) -> Result<Timecode, Error> {
        let located = self.located(clip)?;
        let track = &self.tracks[located.rank];
        if !matches!(track.kind(), TrackKind::Video | TrackKind::Audio) {
            return Err(NestError::WrongKind { track: track.id() }.into());
        }
        let range = located.whole.timeline_range()?;
        let cuts = [range.start(), range.end()];
        if cuts.iter().any(|at| track.transition_at(*at).is_some()) {
            return Err(NestError::Transition { clip }.into());
        }
        if let Some(group) = self.link_of(clip)
            && group
                .members()
                .iter()
                .any(|member| !chosen.contains(member))
        {
            let group = group.id();
            return Err(NestError::SplitsLink { clip, group }.into());
        }
        Ok(range.start())
    }

    /// Les pistes du contenu : pour chaque piste qui porte un clip choisi,
    /// dans l'ordre d'empilement, ces clips avancés de `at`.
    fn contents(&self, chosen: &BTreeSet<ClipId>, at: Timecode) -> Result<Vec<Track>, Error> {
        let mut tracks = Vec::new();
        for track in &self.tracks {
            let taken: Vec<&Clip> = track
                .clips()
                .values()
                .filter(|clip| chosen.contains(&clip.id))
                .collect();
            if taken.is_empty() {
                continue;
            }
            let mut content = Track::new(track.id(), track.kind(), track.name.clone());
            for clip in taken {
                let mut moved = clip.clone();
                moved.position = clip.position.checked_sub(at)?;
                content.add_clip(moved)?;
            }
            tracks.push(content);
        }
        Ok(tracks)
    }

    /// Rien, ou le refus d'un clip non choisi qui occupe la place du bloc.
    fn check_room(&self, plan: &Nesting) -> Result<(), Error> {
        let place = TimeRange::new(plan.at, plan.nest.duration())?;
        let Some(track) = self.track(plan.track) else {
            return Err(Error::UnknownTrack { track: plan.track });
        };
        let inside: Vec<&Clip> = track.clips_in(place).collect();
        let first = inside.iter().find(|clip| plan.clips.contains(&clip.id));
        let other = inside.iter().find(|clip| !plan.clips.contains(&clip.id));
        match (first, other) {
            (Some(first), Some(other)) => Err(Error::Overlap {
                track: plan.track,
                a: other.id,
                b: first.id,
            }),
            _ => Ok(()),
        }
    }

    /// Une timeline aux réglages `settings`, au générateur `ids`, qui porte
    /// `tracks` telles quelles : celle qu'un bloc monte pour se rendre et
    /// pour se désimbriquer (`nest.rs`).
    ///
    /// # Errors
    ///
    /// Ce que la pose d'un clip refuse, identifiant porté deux fois
    /// compris.
    pub(crate) fn mounted(
        settings: TimelineSettings,
        ids: IdGen,
        tracks: &[Track],
    ) -> Result<Self, Error> {
        let mut timeline = Self::new(settings);
        timeline.ids = ids;
        for track in tracks {
            let empty = Track::new(track.id(), track.kind(), track.name.clone());
            timeline.tracks.push(empty);
            for clip in track.clips().values() {
                timeline.place(track.id(), clip.clone())?;
            }
        }
        Ok(timeline)
    }
}
