//! Retirer : un clip en refermant le trou (`ripple_delete`), un intervalle
//! d'une piste en le laissant (`lift`), un intervalle de toutes les pistes
//! en le refermant (`extract`).
//!
//! Les trois se composent des écritures de `clips` et, pour les deux
//! ripple, du pas commun qui referme un trou d'une piste : ce qui commence
//! à sa fin ou après avance de sa durée, transitions et calques compris —
//! la piste calcule et écrit ([`Track::plan_close`], [`Track::apply_close`]),
//! la timeline note dans son index la nouvelle position de chaque clip
//! avancé. Comme à l'insertion, chaque piste est jugée avant que la
//! première ne soit écrite : rien n'est écrit sur refus. Un calque
//! entièrement dans le trou part avec lui ; un calque qu'une borne
//! traverse n'est pas rogné, il reste en place, et si un calque qui avance
//! le rattrapait, le retrait est refusé. Les marqueurs et les régions ne
//! bougent jamais : ils annotent des instants de la timeline, pas des
//! clips.
//!
//! `lift` retire sans rien déplacer, `extract` retire sur toutes les
//! pistes non verrouillées ; `property` tient les trois sous `proptest`.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timeline::Timeline;
use crate::track::stored_range;

mod extract;
mod lift;
#[cfg(test)]
mod property;

impl Timeline {
    /// Retire le clip `clip` de la piste `track`, le rend, et referme le
    /// trou : tout ce qui y commence à sa fin ou après avance de sa durée
    /// timeline. Les transitions des coupes qui suivent avancent avec leur
    /// clip ; celles des deux coupes du clip retiré partent avec lui, et la
    /// coupe refermée n'en porte pas. Sur une piste texte, un calque
    /// entièrement sous le clip part avec lui ; un calque qu'une borne du
    /// clip traverse n'est pas rogné et reste en place. Un clip lié quitte
    /// son groupe, qui se dissout s'il n'en reste qu'un.
    ///
    /// Les autres pistes ne bougent pas.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si la piste est verrouillée ;
    /// [`Error::ClipNotOnTrack`] si la piste ne porte pas ce clip ;
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap) si un
    /// calque qui avance rattraperait un calque que la fin du clip traverse ;
    /// [`Error::Overflow`] si un clip, une coupe ou un calque avancé sort de
    /// l'étendue de [`Timecode`](crate::Timecode). Rien n'est écrit sur refus.
    pub fn ripple_delete(&mut self, track: TrackId, clip: ClipId) -> Result<Clip, Error> {
        let rank = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        if self.tracks[rank].locked {
            return Err(Error::TrackLocked { track });
        }
        let placement = self
            .index
            .get(clip)
            .filter(|placement| placement.track == track)
            .ok_or(Error::ClipNotOnTrack { track, clip })?;
        // L'index le place sur la piste à cet instant, sauf si l'état a été
        // écrit hors des opérations.
        let gap = self.tracks[rank]
            .clips()
            .get(&placement.start)
            .map(stored_range)
            .ok_or(Error::ClipIndexMismatch { clip })?;
        self.check_close(rank, gap)?;
        let removed = self
            .remove_clip(clip)
            .ok_or(Error::ClipIndexMismatch { clip })?;
        self.close(rank, gap)?;
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(removed)
    }

    /// Ce que refermer `gap` sur la piste de rang `rank` refuserait, jugé
    /// sans rien écrire ([`Track::plan_close`]).
    ///
    /// # Errors
    ///
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap) si un
    /// calque qui avance rattraperait un calque qui reste ; [`Error::Overflow`]
    /// si la nouvelle position d'un clip, d'une coupe ou d'un calque sort de
    /// l'étendue de [`Timecode`](crate::Timecode).
    pub(super) fn check_close(&self, rank: usize, gap: TimeRange) -> Result<(), Error> {
        self.tracks[rank].plan_close(gap).map(drop)
    }

    /// Referme `gap` sur la piste de rang `rank`, que ses clips ont quitté :
    /// les calques entièrement dedans partent, ce qui commence à sa fin ou
    /// après avance de sa durée, et l'index par identifiant suit.
    ///
    /// # Errors
    ///
    /// Ce que [`Timeline::check_close`] a jugé avant, et qui ne se produit
    /// donc plus.
    pub(super) fn close(&mut self, rank: usize, gap: TimeRange) -> Result<(), Error> {
        let closing = self.tracks[rank].plan_close(gap)?;
        self.reindex(rank, closing.clips());
        self.tracks[rank].apply_close(closing);
        // Sans les liens : le clip rogné dont c'est le pas est ôté, pas reposé.
        debug_assert_eq!(self.check_placement(), Ok(()));
        Ok(())
    }
}

// Les aides sont `pub(super)` : `lift`, `extract` et `property` retirent
// des mêmes timelines et relisent les pistes de la même façon.
#[cfg(test)]
mod tests {
    use crate::timecode::Timecode;
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::track::tests::layer_at;
    use crate::track::{Track, TrackKind};
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    pub(super) fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
        timeline.track(id).ok_or(Error::UnknownTrack { track: id })
    }

    pub(super) fn track_mut(timeline: &mut Timeline, id: TrackId) -> Result<&mut Track, Error> {
        timeline
            .track_mut(id)
            .ok_or(Error::UnknownTrack { track: id })
    }

    /// Intervalles des clips de la piste, dans l'ordre de l'index.
    pub(super) fn spans(timeline: &Timeline, id: TrackId) -> Result<Vec<TimeRange>, Error> {
        track_of(timeline, id)?
            .clips()
            .values()
            .map(Clip::timeline_range)
            .collect()
    }

    /// Intervalles des calques de la piste, dans l'ordre de l'index.
    pub(super) fn layer_spans(timeline: &Timeline, id: TrackId) -> Result<Vec<TimeRange>, Error> {
        Ok(track_of(timeline, id)?
            .layers()
            .map(|layer| layer.range)
            .collect())
    }

    /// `[start, end)` en secondes entières.
    pub(super) fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(seconds(start)?, seconds(end)?)
    }

    pub(super) fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    /// `[0, 2)`, `[2, 4)`, `[4, 6)` sur une piste vidéo, un fondu d'une
    /// demi-seconde sur chaque coupe.
    pub(super) fn three_faded(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3]), Error> {
        let (track, first) = placed(timeline, 0, 2)?;
        let second = seconds_at(timeline, 2, 2)?;
        let third = seconds_at(timeline, 4, 2)?;
        timeline.add_clip(track, second.clone())?;
        timeline.add_clip(track, third.clone())?;
        for at in [2, 4] {
            track_mut(timeline, track)?.set_transition(seconds(at)?, fade(1, 2)?)?;
        }
        Ok((track, [first, second, third]))
    }

    #[test]
    fn ripple_delete_shortens_the_timeline_by_exactly_the_duration_of_the_clip() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [first, second, third]) = three_faded(&mut timeline)?;
        let (other, _) = placed(&mut timeline, 1, 2)?;
        assert_eq!(timeline.ripple_delete(track, second.id)?, second);
        assert_eq!(timeline.duration(), seconds(4)?);
        assert_eq!(spans(&timeline, track)?, [span(0, 2)?, span(2, 4)?]);
        assert_eq!(
            spans(&timeline, other)?,
            [span(1, 3)?],
            "l'autre piste ne bouge pas"
        );
        let moved = track_of(&timeline, track)?.clip_at(seconds(2)?).cloned();
        assert_eq!(
            moved.clone().map(|clip| (clip.id, clip.source)),
            Some((third.id, third.source)),
            "avancé, pas rogné"
        );
        assert_eq!(timeline.remove_clip(second.id), None, "oublié de l'index");
        assert_eq!(timeline.remove_clip(third.id), moved, "l'index suit");
        assert_eq!(timeline.remove_clip(first.id), Some(first));
        timeline.check_invariants()
    }

    #[test]
    fn ripple_delete_drops_the_transitions_of_the_clip_and_moves_the_following_ones() -> TestResult
    {
        let mut timeline = timeline()?;
        let (track, [_, second, _]) = three_faded(&mut timeline)?;
        let fourth = seconds_at(&mut timeline, 6, 2)?;
        timeline.add_clip(track, fourth)?;
        track_mut(&mut timeline, track)?.set_transition(seconds(6)?, fade(1, 4)?)?;
        timeline.ripple_delete(track, second.id)?;
        let read = track_of(&timeline, track)?;
        assert_eq!(
            read.transition_at(seconds(2)?),
            None,
            "la coupe refermée est neuve"
        );
        assert_eq!(
            read.transition_at(seconds(4)?),
            Some(&fade(1, 4)?),
            "la coupe en 6 a avancé de 2 s avec ses clips"
        );
        assert_eq!(read.transition_at(seconds(6)?), None);
        timeline.check_invariants()
    }

    #[test]
    fn ripple_delete_of_the_last_clip_moves_nothing_and_of_the_first_moves_all() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [first, _, third]) = three_faded(&mut timeline)?;
        timeline.ripple_delete(track, third.id)?;
        assert_eq!(spans(&timeline, track)?, [span(0, 2)?, span(2, 4)?]);
        timeline.ripple_delete(track, first.id)?;
        assert_eq!(spans(&timeline, track)?, [span(0, 2)?]);
        assert_eq!(timeline.duration(), seconds(2)?);
        timeline.check_invariants()
    }

    #[test]
    fn ripple_delete_takes_the_layers_under_the_clip_and_advances_those_after() -> TestResult {
        let mut timeline = timeline()?;
        let text = timeline.add_track(TrackKind::Text, "T")?;
        let clip = seconds_at(&mut timeline, 2, 2)?;
        timeline.add_clip(text, clip.clone())?;
        for (at, seconds) in [(0, 1), (2, 1), (5, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, text)?.add_layer(layer)?;
        }
        timeline.ripple_delete(text, clip.id)?;
        assert_eq!(layer_spans(&timeline, text)?, [span(0, 1)?, span(3, 4)?]);
        assert!(spans(&timeline, text)?.is_empty());
        timeline.check_invariants()
    }

    #[test]
    fn ripple_delete_refuses_a_locked_track_a_clip_elsewhere_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, second, _]) = three_faded(&mut timeline)?;
        let (other, elsewhere) = placed(&mut timeline, 0, 1)?;
        let refused = timeline.ripple_delete(track, elsewhere.id);
        assert_eq!(
            refused,
            Err(Error::ClipNotOnTrack {
                track,
                clip: elsewhere.id
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(8) absent de la piste TrackId(0)".to_owned())
        );
        let unknown: ClipId = timeline.fresh()?;
        assert_eq!(
            timeline.ripple_delete(track, unknown),
            Err(Error::ClipNotOnTrack {
                track,
                clip: unknown
            })
        );
        let stranger: TrackId = timeline.fresh()?;
        assert_eq!(
            timeline.ripple_delete(stranger, second.id),
            Err(Error::UnknownTrack { track: stranger })
        );
        track_mut(&mut timeline, track)?.locked = true;
        assert_eq!(
            timeline.ripple_delete(track, second.id),
            Err(Error::TrackLocked { track })
        );
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 2)?, span(2, 4)?, span(4, 6)?],
            "rien d'écrit"
        );
        assert_eq!(spans(&timeline, other)?, [span(0, 1)?]);
        timeline.check_invariants()
    }
}
