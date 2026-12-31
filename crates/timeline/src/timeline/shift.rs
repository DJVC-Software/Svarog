//! Reculer une piste depuis un instant : scinder le clip que l'instant
//! traverse, puis reculer tout ce qui commence là ou après, l'index par
//! identifiant suivant.
//!
//! C'est le pas commun des opérations ripple — `insert` ici, `trim` pour
//! ce qui suit un clip qui s'allonge, `remove` à l'envers pour refermer un
//! trou — et il se joue en deux temps sur chaque piste :
//! [`Timeline::check_ripple`] rend tout refus sans rien écrire,
//! [`Timeline::ripple`] écrit ce qui a été jugé. Une opération qui recule
//! plusieurs pistes juge chacune avant d'écrire la première : rien n'est
//! écrit sur refus. La piste calcule et écrit le recul
//! ([`Track::plan_shift`], [`Track::apply_shift`]) ; la timeline, seule à
//! tenir l'index, y note la nouvelle position de chaque clip reculé.

use crate::clip::Clip;
use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Placement;
use crate::timeline::split::kept_transitions;
use crate::track::Track;
use crate::track::shift::shifted;

impl Timeline {
    /// Ce que le recul de `delta` de la piste de rang `rank` depuis `at`
    /// refuserait, jugé sans rien écrire : la scission du clip que `at`
    /// traverse, par le jugement de [`Timeline::split`], sa moitié droite
    /// reculée, puis le recul de tout ce qui commence en `at` ou après.
    ///
    /// # Errors
    ///
    /// [`Error::TransitionTooLong`] si une transition posée sur une coupe
    /// du clip scindé dure plus que la moitié qui la garderait ;
    /// [`Error::Overflow`] si l'instant de coupe dans la source, ou la
    /// nouvelle position ou fin d'un clip ou d'un calque, sort de l'étendue
    /// de [`Timecode`].
    pub(super) fn check_ripple(
        &self,
        rank: usize,
        at: Timecode,
        delta: Timecode,
    ) -> Result<(), Error> {
        let track = &self.tracks[rank];
        if let Some(whole) = crossed(track, at) {
            // `crossed` a placé `at` strictement à l'intérieur du clip.
            let halves = whole
                .split_at(at)?
                .ok_or(Error::AtBoundary { clip: whole.id, at })?;
            kept_transitions(track, &halves)?;
            shifted(&halves.1, delta)?;
        }
        track.plan_shift(at, delta).map(drop)
    }

    /// Scinde le clip que `at` traverse sur la piste de rang `rank`, s'il y
    /// en a un — lui seul, sans ses membres liés : une insertion ne se
    /// propage pas —, puis recule de `delta` tout ce qui y commence en `at`
    /// ou après : clips, calques, transitions de leurs coupes — celle posée
    /// en `at` même est retirée, sa coupe n'existant plus
    /// ([`Track::plan_shift`]). L'index par identifiant suit.
    ///
    /// # Errors
    ///
    /// Ce que [`Timeline::check_ripple`] a jugé avant, et qui ne se produit
    /// donc plus, sauf [`Error::IdsExhausted`] après `2^64 − 1`
    /// identifiants.
    pub(super) fn ripple(
        &mut self,
        rank: usize,
        at: Timecode,
        delta: Timecode,
    ) -> Result<(), Error> {
        if crossed(&self.tracks[rank], at).is_some() {
            self.split_alone(rank, at)?;
        }
        self.shift_from(rank, at, delta)
    }

    /// Recule de `delta` tout ce qui commence en `at` ou après sur la piste
    /// de rang `rank`, et note la nouvelle position de chaque clip reculé
    /// dans l'index. Rien n'est écrit sur refus. C'est aussi le pas d'un
    /// ripple qui ne scinde rien : `trim`, pour ce qui suit un clip qui
    /// s'allonge. `delta` est positif ; ce qui avance passe par `remove`,
    /// qui prouve la place ([`Track::plan_close`]).
    ///
    /// # Errors
    ///
    /// Ceux de [`Track::plan_shift`].
    pub(super) fn shift_from(
        &mut self,
        rank: usize,
        at: Timecode,
        delta: Timecode,
    ) -> Result<(), Error> {
        let shift = self.tracks[rank].plan_shift(at, delta)?;
        self.reindex(rank, shift.clips());
        self.tracks[rank].apply_shift(shift);
        // Sans les liens : le clip rogné dont c'est le pas est ôté, pas reposé.
        debug_assert_eq!(self.check_placement(), Ok(()));
        Ok(())
    }

    /// Note dans l'index la nouvelle position des clips de la piste de rang
    /// `rank` qu'un recul ou une avance déplace, avant que la piste ne
    /// l'écrive (`remove` referme un trou par le même chemin).
    pub(super) fn reindex(&mut self, rank: usize, moved: &[Clip]) {
        let track = self.tracks[rank].id();
        for clip in moved {
            let placement = Placement {
                track,
                start: clip.position,
            };
            self.index.insert(clip.id, placement);
        }
    }
}

/// Le clip que `at` traverse sur la piste, s'il y en a un : celui qu'un
/// recul depuis `at` scinde. Sur une borne ou dans un trou, rien à
/// scinder — ce sont les deux seuls refus de [`Track::clip_around`].
fn crossed(track: &Track, at: Timecode) -> Option<Clip> {
    track.clip_around(at).ok().cloned()
}

#[cfg(test)]
mod tests {
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::track::TrackKind;
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    /// Instants de début des clips de la piste, dans l'ordre de l'index.
    fn starts(timeline: &Timeline, rank: usize) -> Vec<Timecode> {
        timeline.tracks()[rank].clips().keys().copied().collect()
    }

    #[test]
    fn ripple_splits_the_crossed_clip_and_moves_its_right_half_with_what_follows() -> TestResult {
        let mut timeline = timeline()?;
        let (track, whole) = placed(&mut timeline, 0, 4)?;
        let next = seconds_at(&mut timeline, 5, 1)?;
        timeline.add_clip(track, next.clone())?;
        timeline.check_ripple(0, seconds(1)?, seconds(2)?)?;
        timeline.ripple(0, seconds(1)?, seconds(2)?)?;
        assert_eq!(
            starts(&timeline, 0),
            [seconds(0)?, seconds(3)?, seconds(7)?]
        );
        let placed = &timeline.tracks()[0];
        assert_eq!(
            placed
                .clip_at(seconds(0)?)
                .map(|clip| (clip.id, clip.source.end())),
            Some((whole.id, seconds(1)?)),
            "la moitié gauche garde l'identifiant et une seconde de source"
        );
        assert_eq!(
            placed.clip_at(seconds(3)?).map(|clip| clip.source.start()),
            Some(seconds(1)?),
            "la droite reprend la source où la gauche s'arrête"
        );
        assert_eq!(
            timeline.remove_clip(next.id).map(|clip| clip.position),
            Some(seconds(7)?),
            "l'index suit"
        );
        timeline.check_invariants()
    }

    #[test]
    fn ripple_moves_the_transitions_with_their_cut_and_drops_the_one_on_the_instant() -> TestResult
    {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 0, 2)?;
        for at in [2, 3] {
            let clip = seconds_at(&mut timeline, at, 1)?;
            timeline.add_clip(track, clip)?;
        }
        let placed = timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?;
        placed.set_transition(seconds(2)?, fade(1, 2)?)?;
        placed.set_transition(seconds(3)?, fade(1, 4)?)?;
        timeline.check_ripple(0, seconds(1)?, seconds(1)?)?;
        timeline.ripple(0, seconds(1)?, seconds(1)?)?;
        let placed = &timeline.tracks()[0];
        assert_eq!(
            placed.transition_at(seconds(3)?),
            Some(&fade(1, 2)?),
            "reposée par la scission sur la fin de la droite, puis reculée"
        );
        assert_eq!(placed.transition_at(seconds(4)?), Some(&fade(1, 4)?));
        assert_eq!(placed.transition_at(seconds(2)?), None);
        timeline.check_ripple(0, seconds(3)?, seconds(1)?)?;
        timeline.ripple(0, seconds(3)?, seconds(1)?)?;
        let placed = &timeline.tracks()[0];
        assert_eq!(
            placed.transition_at(seconds(3)?),
            None,
            "sa coupe n'existe plus"
        );
        assert_eq!(placed.transition_at(seconds(5)?), Some(&fade(1, 4)?));
        timeline.check_invariants()
    }

    #[test]
    fn check_ripple_refuses_what_split_refuses_and_ripple_is_never_reached() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 0, 2)?;
        let second = seconds_at(&mut timeline, 2, 2)?;
        timeline.add_clip(track, second)?;
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .set_transition(seconds(2)?, fade(3, 2)?)?;
        assert_eq!(
            timeline.check_ripple(0, seconds(3)?, seconds(1)?),
            Err(Error::TransitionTooLong {
                at: seconds(2)?,
                max: seconds(1)?,
            })
        );
        assert_eq!(
            starts(&timeline, 0),
            [seconds(0)?, seconds(2)?],
            "rien d'écrit"
        );
        timeline.check_invariants()
    }

    #[test]
    fn check_ripple_refuses_a_right_half_or_a_layer_that_would_leave_the_type() -> TestResult {
        let mut timeline = timeline()?;
        let track = timeline.add_track(TrackKind::Text, "T")?;
        let mut last = seconds_at(&mut timeline, 0, 2)?;
        last.position = Timecode::new(i64::MAX - 2, 1)?;
        // Si loin, le numéro de trame déborde `i64` et `add_clip` refuse
        // avant de juger le ripple (SV-266) : la pose interne écrit l'état
        // que `check_ripple` doit voir.
        timeline.place(track, last.clone())?;
        let at = Timecode::new(i64::MAX - 1, 1)?;
        assert!(
            matches!(
                timeline.check_ripple(0, at, seconds(1)?),
                Err(Error::Overflow { .. })
            ),
            "la moitié droite finirait après i64"
        );
        timeline.remove_clip(last.id);
        let layer = crate::track::tests::layer_at(&mut timeline.ids, 0, 1)?;
        let mut late = layer;
        late.range = crate::range::TimeRange::new(Timecode::new(i64::MAX - 1, 1)?, seconds(1)?)?;
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .add_layer(late)?;
        assert!(
            matches!(
                timeline.check_ripple(0, seconds(0)?, seconds(1)?),
                Err(Error::Overflow { .. })
            ),
            "le calque finirait après i64"
        );
        timeline.check_invariants()
    }
}
