//! Faire glisser un clip entre ses deux voisins : il se décale de `delta`,
//! le précédent s'étend et le suivant se rogne d'autant, et la piste garde
//! sa durée.
//!
//! C'est le slide des éditeurs, et trois rognages à la fois : la sortie du
//! voisin précédent et l'entrée du suivant se déplacent de `delta` comme
//! par [`Clip::trimmed`], la source suivant à la vitesse de chacun et
//! restant dans son média — le domaine n'a que les identifiants des
//! voisins, l'appelant passe le catalogue —, et le clip lui-même se pose
//! `delta` plus loin, sa source intacte. Un trou entre le clip et un
//! voisin se déplace avec lui ; ce qui précède le voisin précédent et ce
//! qui suit le suivant ne bouge pas, ni les bornes extérieures des deux
//! voisins. Un voisin qui manque refuse, et un voisin qui n'a pas la
//! source pour s'étendre, ou qui ne garderait rien, aussi. Les quatre
//! coupes que les trois clips touchent gardent leur transition si elle
//! tient encore dans les clips rognés — les deux du clip déplacé suivent
//! avec lui —, sinon refus, comme pour `trim`. Tout est jugé (`plan`)
//! avant la première écriture ; rien n'est écrit sur refus. Un slide ne
//! se propage pas aux membres liés du clip décalé, qui garde son lien :
//! il étend et rogne deux voisins que le lien ne nomme pas.

use std::cmp::min;
use std::ops::Bound::{Excluded, Unbounded};

use crate::catalog::{MediaCatalog, MediaLookup};
use crate::clip::Clip;
use crate::error::Error;
use crate::ids::ClipId;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::track::shift::shifted;
use crate::track::{Track, stored_range};
use crate::transition::Transition;
use crate::trim::Edge;

#[cfg(test)]
mod tests;

/// Ce que le slide écrira : les trois clips à leur nouvelle place, et les
/// transitions à reposer sur leur coupe une fois les clips posés.
struct Plan {
    before: Clip,
    moved: Clip,
    after: Clip,
    kept: Vec<(Timecode, Transition)>,
}

impl Timeline {
    /// Décale de `delta` le clip `clip` entre ses deux voisins sur sa
    /// piste : le voisin précédent finit `delta` plus loin, le suivant
    /// commence `delta` plus loin, leurs sources suivant à la vitesse de
    /// chacun, et rien d'autre ne bouge — la durée de la piste ne change
    /// pas. `catalog` porte les médias des deux voisins, que la timeline
    /// ne garde pas : leur durée borne les sources étendues.
    ///
    /// Positif, `delta` étend le précédent et rogne le suivant ; négatif,
    /// l'inverse. La source du clip décalé ne change pas. Un trou entre le
    /// clip et un voisin se décale avec lui. Les transitions des deux
    /// coupes du clip suivent avec lui ; celles des bornes extérieures des
    /// voisins restent ; chacune doit encore tenir dans les clips rognés.
    /// Un `delta` nul ne change rien. Un clip lié glisse seul, sans ses
    /// membres, et garde son lien.
    ///
    /// ```
    /// use std::num::NonZeroU32;
    ///
    /// use svarog_timeline::{
    ///     Clip, Edge, Error, FrameRate, MediaCatalog, MediaRef, TimeRange, Timecode, Timeline,
    ///     TimelineSettings, TrackKind,
    /// };
    ///
    /// # fn main() -> Result<(), Error> {
    /// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
    /// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
    /// let mut timeline = Timeline::new(settings);
    /// let video = timeline.add_track(TrackKind::Video, "V1")?;
    /// let media = MediaRef {
    ///     id: timeline.fresh()?,
    ///     duration: Timecode::new(10, 1)?,
    ///     has_video: true,
    ///     audio_channels: 0,
    ///     frame_rate: Some(FrameRate::FPS_25),
    /// };
    /// let catalog: MediaCatalog = [media].into_iter().collect();
    /// // Trois clips de 2 s bout à bout, chacun sur la suite de la source.
    /// let mut ids = Vec::new();
    /// for at in [0, 2, 4] {
    ///     let at = Timecode::new(at, 1)?;
    ///     let source = TimeRange::new(at, Timecode::new(2, 1)?)?;
    ///     let clip = Clip::new(timeline.fresh()?, &media, source, at)?;
    ///     ids.push(clip.id);
    ///     timeline.add_clip(video, clip)?;
    /// }
    /// // Le clip du milieu glisse d'une seconde : le premier s'étend
    /// // jusqu'à 3 s, le dernier commence à 5 s, la piste dure toujours 6 s.
    /// timeline.slide(ids[1], Timecode::new(1, 1)?, &catalog)?;
    /// assert_eq!(timeline.duration(), Timecode::new(6, 1)?);
    /// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
    /// let at = |seconds| Timecode::new(seconds, 1);
    /// assert_eq!(track.clip_at(at(2)?).map(|clip| clip.id), Some(ids[0]));
    /// assert_eq!(track.clip_at(at(3)?).map(|clip| clip.id), Some(ids[1]));
    /// assert_eq!(track.clip_at(at(5)?).map(|clip| clip.id), Some(ids[2]));
    /// // La source du clip glissé ne change pas ; celles des voisins suivent.
    /// let middle = track.clip_at(at(3)?).ok_or(Error::NoClipAt { track: video, at: at(3)? })?;
    /// assert_eq!(middle.source, TimeRange::new(at(2)?, at(2)?)?);
    /// let last = track.clip_at(at(5)?).ok_or(Error::NoClipAt { track: video, at: at(5)? })?;
    /// assert_eq!(last.source, TimeRange::new(at(5)?, at(1)?)?);
    /// // Le premier clip n'a pas de voisin avant lui : refus.
    /// let refused = timeline.slide(ids[0], Timecode::new(1, 1)?, &catalog);
    /// assert_eq!(refused, Err(Error::NoNeighbour { clip: ids[0], edge: Edge::In }));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si sa piste est verrouillée ;
    /// [`Error::NoNeighbour`] si aucun clip ne précède ou ne suit le clip
    /// sur sa piste ; [`Error::UnknownMedia`] si le média d'un voisin
    /// n'est pas au catalogue ; [`Error::EmptyRange`] si la borne déplacée
    /// d'un voisin atteindrait son autre borne, ne laissant rien de lui ;
    /// [`Error::SourceExhausted`] si la source étendue d'un voisin
    /// commencerait avant zéro ou finirait après la durée de son média ;
    /// [`Error::Overflow`] si une borne, sur la piste ou dans une source,
    /// sort de l'étendue de [`Timecode`] ; [`Error::TransitionTooLong`]
    /// si une transition gardée ne tient plus dans un clip rogné. Rien
    /// n'est écrit sur refus.
    pub fn slide(
        &mut self,
        clip: ClipId,
        delta: Timecode,
        catalog: &MediaCatalog,
    ) -> Result<(), Error> {
        self.on_grid(delta)?;
        let Located { rank, whole } = self.located(clip)?;
        if delta.num() == 0 {
            return Ok(());
        }
        let Plan {
            before,
            moved,
            after,
            kept,
        } = plan(&self.tracks[rank], &whole, delta, catalog)?;
        let track = self.tracks[rank].id();
        for id in [before.id, clip, after.id] {
            self.take_clip(id)
                .ok_or(Error::ClipIndexMismatch { clip: id })?;
        }
        for placed in [before, moved, after] {
            self.place(track, placed)?;
        }
        for (cut, transition) in kept {
            self.tracks[rank].set_transition(cut, transition)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }
}

/// Juge le slide de `whole` par `delta` sur sa piste, sans rien écrire.
///
/// # Errors
///
/// Ceux de [`Timeline::slide`], hors [`Error::UnknownClip`] et
/// [`Error::TrackLocked`], jugés avant.
fn plan(
    track: &Track,
    whole: &Clip,
    delta: Timecode,
    catalog: &MediaCatalog,
) -> Result<Plan, Error> {
    let (previous, next) = neighbours(track, whole)?;
    let before = previous.trimmed(Edge::Out, delta, catalog.media_of(previous)?)?;
    let after = next.trimmed(Edge::In, delta, catalog.media_of(next)?)?;
    let moved = shifted(whole, delta)?;
    let kept = kept_transitions(track, [previous, whole, next], [&before, &moved, &after])?;
    Ok(Plan {
        before,
        moved,
        after,
        kept,
    })
}

/// Les deux clips entre lesquels `whole` glisse : le dernier à commencer
/// avant lui, le premier à commencer après.
///
/// # Errors
///
/// [`Error::NoNeighbour`] côté `In` sans clip avant, côté `Out` sans clip
/// après.
fn neighbours<'a>(track: &'a Track, whole: &Clip) -> Result<(&'a Clip, &'a Clip), Error> {
    let missing = |edge| Error::NoNeighbour {
        clip: whole.id,
        edge,
    };
    let clips = track.clips();
    let previous = clips.range(..whole.position).next_back();
    let next = clips.range((Excluded(whole.position), Unbounded)).next();
    Ok((
        previous.map(|(_, clip)| clip).ok_or(missing(Edge::In))?,
        next.map(|(_, clip)| clip).ok_or(missing(Edge::Out))?,
    ))
}

/// Les transitions des quatre coupes que le slide touche, sur leur coupe
/// d'après : l'entrée du précédent et la sortie du suivant restent où
/// elles sont, les deux coupes du clip décalé suivent de `delta`. `was`
/// et `now` sont les trois clips avant et après, dans l'ordre de la piste.
///
/// # Errors
///
/// [`Error::TransitionTooLong`] nommant la coupe d'origine et la durée du
/// clip rogné qui ne la tient plus ; ceux de [`Clip::timeline_range`] sur
/// un clip d'après.
fn kept_transitions(
    track: &Track,
    was: [&Clip; 3],
    now: [&Clip; 3],
) -> Result<Vec<(Timecode, Transition)>, Error> {
    let old = stored_range(was[1]);
    let new = now[1].timeline_range()?;
    let lasts = [
        now[0].timeline_range()?.duration(),
        new.duration(),
        now[2].timeline_range()?.duration(),
    ];
    let mut kept = Vec::with_capacity(4);
    // Aux bornes extérieures, l'autre clip de la coupe ne change pas et
    // tenait déjà la transition : seul le voisin rogné est à juger.
    kept.extend(track.transition_kept(stored_range(was[0]).start(), lasts[0])?);
    let entry = track.transition_kept(old.start(), min(lasts[0], lasts[1]))?;
    kept.extend(entry.map(|(_, transition)| (new.start(), transition)));
    let exit = track.transition_kept(old.end(), min(lasts[1], lasts[2]))?;
    kept.extend(exit.map(|(_, transition)| (new.end(), transition)));
    kept.extend(track.transition_kept(stored_range(was[2]).end(), lasts[2])?);
    Ok(kept)
}
