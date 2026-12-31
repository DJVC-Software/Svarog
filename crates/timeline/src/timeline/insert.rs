//! Insérer un clip à un instant : ce qui suit recule de sa durée.
//!
//! L'opération de base du montage. Le clip que `at` traverse est scindé
//! (`timeline/split.rs`, lui seul : un clip lié n'entraîne pas ses
//! membres), tout ce qui commence en `at` ou après recule de
//! la durée timeline du clip inséré (`timeline/shift.rs`) — sur la piste
//! visée et, avec `ripple_all_tracks`, sur toutes les autres sauf les
//! verrouillées (`ripple`) —, puis le clip est posé en `at`. Chaque piste
//! est jugée avant que la première ne soit écrite : rien n'est écrit sur
//! refus. La propriété — invariants tenus, durée totale augmentée de celle
//! du clip, aucun chevauchement — se tient sous `proptest` (`property`).
//!
//! C'est la première opération d'édition à honorer `Track::locked` ; les
//! suivantes — `overwrite` (SV-033), `trim` (SV-035) — devront la reprendre.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;

#[cfg(test)]
mod property;
mod ripple;

/// Où et comment insérer : la piste, l'instant, et si les autres pistes
/// reculent aussi. Une structure et non trois paramètres : avec le clip,
/// l'opération en aurait cinq (docs/INGENIERIE.md § 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insertion {
    /// Piste qui reçoit le clip.
    pub track: TrackId,
    /// Instant où le clip commence, et depuis lequel ce qui suit recule.
    pub at: Timecode,
    /// Reculer aussi les autres pistes, sauf les verrouillées.
    pub ripple_all_tracks: bool,
}

impl Timeline {
    /// Pose `clip` en `at` sur la piste `track` de `insertion` et rend son
    /// identifiant, après avoir reculé de sa durée timeline tout ce qui y
    /// commence en `at` ou après.
    ///
    /// La `position` du clip est remplacée par `at`. Un clip que `at`
    /// traverse est scindé comme par [`Timeline::split`] — lui seul, sans
    /// ses membres liés, et sa moitié droite, neuve, n'est liée à rien —,
    /// et cette moitié recule avec le reste. Les transitions des coupes
    /// après `at` suivent leur clip ; celle posée en `at` même est
    /// retirée, sa coupe n'existant plus, comme avec le clip qui la quitte.
    ///
    /// Avec `ripple_all_tracks`, les autres pistes reculent de même —
    /// clips, scindés s'il le faut, et calques texte, sauf un calque que
    /// `at` traverse, que rien ne scinde et qui garde sa place —, hormis
    /// les pistes verrouillées, qui restent en place : c'est à cela que
    /// sert le verrou, tenir un lit musical sous un montage qui bouge. Les
    /// marqueurs et les régions ne bougent jamais : ils annotent des
    /// instants de la timeline, pas des clips ; ce qui a été noté à 12 s
    /// reste à 12 s.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si la piste visée est verrouillée ;
    /// [`Error::DuplicateClip`] si un clip de la timeline porte déjà celui
    /// de `clip` ; [`Error::ZeroSpeed`] ou [`Error::Overflow`] si `clip` n'a
    /// pas d'intervalle en `at` ; [`Error::FadesTooLong`] si ses fondus n'y
    /// tiennent pas ; puis, piste par piste dans l'ordre
    /// d'empilement, ce que la scission refuse
    /// ([`Error::TransitionTooLong`], [`Error::Overflow`]) et
    /// [`Error::Overflow`] si un clip ou un calque reculé sort de l'étendue
    /// de [`Timecode`] ; [`Error::IdsExhausted`] après `2^64 − 1`
    /// identifiants. Rien n'est écrit sur refus.
    pub fn insert(&mut self, clip: Clip, insertion: Insertion) -> Result<ClipId, Error> {
        let Insertion {
            track,
            at,
            ripple_all_tracks,
        } = insertion;
        // Avant tout : l'instant et la durée qui recule ce qui suit sont
        // des multiples de la trame, ou rien ne s'écrit (SV-266).
        self.on_grid(at)?;
        self.on_grid(clip.timeline_range()?.duration())?;
        let rank = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        if self.tracks[rank].locked {
            return Err(Error::TrackLocked { track });
        }
        if self.index.contains(clip.id) {
            return Err(Error::DuplicateClip { id: clip.id });
        }
        let clip = Clip {
            position: at,
            ..clip
        };
        // Les fondus se jugent avant le recul : `place` les jugerait aussi,
        // mais après que ce qui suit a bougé (SV-441).
        clip.check_fades()?;
        let delta = clip.timeline_range()?.duration();
        let ranks = self.rippled(rank, ripple_all_tracks);
        for &rippled in &ranks {
            self.check_ripple(rippled, at, delta)?;
        }
        for &rippled in &ranks {
            self.ripple(rippled, at, delta)?;
        }
        let id = clip.id;
        self.place(track, clip)?;
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(id)
    }
}

// Les aides sont `pub(super)` : `ripple` et `property` insèrent dans les
// mêmes timelines et relisent les pistes de la même façon.
#[cfg(test)]
mod tests {
    use crate::range::TimeRange;
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::track::Track;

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

    /// `[start, end)` en secondes entières.
    pub(super) fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(seconds(start)?, seconds(end)?)
    }

    pub(super) const fn insertion(track: TrackId, at: Timecode, all: bool) -> Insertion {
        Insertion {
            track,
            at,
            ripple_all_tracks: all,
        }
    }

    #[test]
    fn insert_in_the_middle_of_a_clip_gives_three_contiguous_clips() -> TestResult {
        let mut timeline = timeline()?;
        let (track, whole) = placed(&mut timeline, 1, 4)?;
        let inserted = seconds_at(&mut timeline, 99, 2)?;
        let id = timeline.insert(inserted.clone(), insertion(track, seconds(3)?, false))?;
        assert_eq!(id, inserted.id);
        assert_eq!(
            spans(&timeline, track)?,
            [span(1, 3)?, span(3, 5)?, span(5, 7)?]
        );
        let clips: Vec<Clip> = track_of(&timeline, track)?
            .clips()
            .values()
            .cloned()
            .collect();
        assert_eq!(clips[0].id, whole.id, "la gauche garde l'identifiant");
        assert_eq!(clips[1].id, inserted.id, "posé en `at`, pas à sa position");
        assert_eq!(clips[0].source, TimeRange::new(seconds(0)?, seconds(2)?)?);
        assert_eq!(clips[2].source, TimeRange::new(seconds(2)?, seconds(2)?)?);
        assert_eq!(clips[2].media, whole.media);
        assert_eq!(timeline.duration(), seconds(7)?);
        assert_eq!(
            timeline.remove_clip(clips[2].id),
            Some(clips[2].clone()),
            "l'index suit"
        );
        timeline.check_invariants()
    }

    #[test]
    fn an_insert_whose_fades_do_not_fit_the_clip_moves_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 0, 2)?;
        let mut long = seconds_at(&mut timeline, 0, 1)?;
        long.fade_in = seconds(1)?;
        long.fade_out = seconds(1)?;
        let before = spans(&timeline, track)?;
        let refused = timeline.insert(long, insertion(track, seconds(1)?, false));
        assert!(
            matches!(refused, Err(Error::FadesTooLong { .. })),
            "{refused:?}"
        );
        assert_eq!(spans(&timeline, track)?, before);
        timeline.check_invariants()
    }

    #[test]
    fn insert_on_a_cut_or_in_a_gap_splits_nothing_and_moves_what_follows() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 0, 1)?;
        for at in [1, 3] {
            let clip = seconds_at(&mut timeline, at, 1)?;
            timeline.add_clip(track, clip)?;
        }
        let on_cut = seconds_at(&mut timeline, 0, 1)?;
        timeline.insert(on_cut, insertion(track, seconds(1)?, false))?;
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 1)?, span(1, 2)?, span(2, 3)?, span(4, 5)?]
        );
        let in_gap = seconds_at(&mut timeline, 0, 1)?;
        // 17/5 s : la quatre-vingt-cinquième trame, dans le trou `[3, 4)`.
        let inside = Timecode::new(17, 5)?;
        timeline.insert(in_gap, insertion(track, inside, false))?;
        let in_the_gap = TimeRange::new(inside, seconds(1)?)?;
        assert_eq!(
            spans(&timeline, track)?,
            [
                span(0, 1)?,
                span(1, 2)?,
                span(2, 3)?,
                in_the_gap,
                span(5, 6)?
            ],
            "seul le clip après le trou recule"
        );
        let after_all = seconds_at(&mut timeline, 0, 1)?;
        timeline.insert(after_all, insertion(track, seconds(9)?, false))?;
        assert_eq!(track_of(&timeline, track)?.clips().len(), 6);
        assert_eq!(timeline.duration(), seconds(10)?);
        timeline.check_invariants()
    }

    #[test]
    fn insert_on_a_locked_track_is_refused_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 0, 4)?;
        track_mut(&mut timeline, track)?.locked = true;
        let inserted = seconds_at(&mut timeline, 0, 1)?;
        let refused = timeline.insert(inserted.clone(), insertion(track, seconds(2)?, true));
        assert_eq!(refused, Err(Error::TrackLocked { track }));
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("piste TrackId(0) verrouillée".to_owned())
        );
        assert_eq!(spans(&timeline, track)?, [span(0, 4)?]);
        assert_eq!(timeline.remove_clip(inserted.id), None, "pas indexé");
        timeline.check_invariants()
    }

    #[test]
    fn insert_refuses_an_unknown_track_and_a_clip_already_placed() -> TestResult {
        let mut timeline = timeline()?;
        let (track, placed_clip) = placed(&mut timeline, 0, 1)?;
        let unknown: TrackId = timeline.fresh()?;
        let inserted = seconds_at(&mut timeline, 0, 1)?;
        assert_eq!(
            timeline.insert(inserted, insertion(unknown, seconds(0)?, false)),
            Err(Error::UnknownTrack { track: unknown })
        );
        assert_eq!(
            timeline.insert(placed_clip.clone(), insertion(track, seconds(5)?, false)),
            Err(Error::DuplicateClip { id: placed_clip.id })
        );
        assert_eq!(spans(&timeline, track)?, [span(0, 1)?], "rien d'écrit");
        timeline.check_invariants()
    }
}
