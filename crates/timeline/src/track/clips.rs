//! Les deux seules écritures dans les clips d'une piste : poser, retirer.
//!
//! Poser refuse un chevauchement ; retirer emporte les transitions posées sur
//! les deux coupes du clip, puisqu'une transition relie deux clips et n'a
//! plus rien à fondre sans l'un d'eux. Les deux sont réservées au crate : la
//! timeline les enveloppe pour tenir son index par identifiant à jour, et
//! rien d'autre ne pose ni ne retire un clip.

use crate::clip::Clip;
use crate::error::Error;
use crate::timecode::Timecode;
use crate::track::{Track, stored_range};

impl Track {
    /// Pose `clip` à sa `position`.
    ///
    /// # Errors
    ///
    /// [`Error::Overlap`] si `clip` partage un instant avec un clip déjà posé ;
    /// [`Error::ZeroSpeed`] ou [`Error::Overflow`] s'il n'a pas d'intervalle
    /// sur la piste ; [`Error::FadesTooLong`] si ses fondus n'y tiennent pas.
    pub(crate) fn add_clip(&mut self, clip: Clip) -> Result<(), Error> {
        let range = clip.timeline_range()?;
        clip.check_fades()?;
        // Les clips posés sont disjoints et triés : seuls le dernier qui
        // commence au plus tard à `range.start` et le premier qui commence
        // après peuvent toucher `clip`.
        let before = self.clips.range(..=range.start()).next_back();
        let after = self.clips.range(range.start()..).next();
        for (_, placed) in before.into_iter().chain(after) {
            if stored_range(placed).overlaps(&range) {
                return Err(Error::Overlap {
                    track: self.id,
                    a: placed.id,
                    b: clip.id,
                });
            }
        }
        self.clips.insert(range.start(), clip);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Retire le clip qui commence en `start` et le rend, avec les
    /// transitions posées sur ses deux coupes ; `None` si aucun clip n'y
    /// commence.
    ///
    /// O(log n) : par la clé de l'index. C'est la timeline qui traduit un
    /// identifiant en instant de début.
    pub(crate) fn remove_clip_at(&mut self, start: Timecode) -> Option<Clip> {
        let clip = self.clips.remove(&start)?;
        let range = stored_range(&clip);
        // Une transition relie deux clips : privée de l'un, elle n'a plus rien
        // à fondre. Le clip était l'entrant de la coupe à son début et le
        // sortant de celle à sa fin.
        self.transitions.remove(&range.start());
        self.transitions.remove(&range.end());
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Some(clip)
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Operation;
    use crate::ids::{ClipId, IdGen};
    use crate::ratio::Ratio;
    use crate::track::tests::{second_at, tiled, track};
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn add_clip_indexes_by_position() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let late = second_at(&mut ids, 5)?;
        let early = second_at(&mut ids, 0)?;
        track.add_clip(late.clone())?;
        track.add_clip(early.clone())?;
        let keys: Vec<_> = track.clips().keys().copied().collect();
        assert_eq!(keys, [early.position, late.position]);
        assert_eq!(track.clips().get(&late.position), Some(&late));
        Ok(())
    }

    #[test]
    fn add_clip_accepts_adjacent_clips() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        track.add_clip(second_at(&mut ids, 1)?)?;
        track.add_clip(second_at(&mut ids, 0)?)?;
        track.add_clip(second_at(&mut ids, 2)?)?;
        assert_eq!(track.clips().len(), 3);
        track.check_invariants()
    }

    #[test]
    fn add_clip_refuses_a_clip_that_overlaps_its_predecessor() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let placed = second_at(&mut ids, 0)?;
        track.add_clip(placed.clone())?;
        let mut late = second_at(&mut ids, 0)?;
        late.position = Timecode::new(999, 1_000)?;
        assert_eq!(
            track.add_clip(late.clone()),
            Err(Error::Overlap {
                track: track.id(),
                a: placed.id,
                b: late.id,
            })
        );
        assert_eq!(track.clips().len(), 1, "rien n'est écrit sur refus");
        Ok(())
    }

    #[test]
    fn add_clip_refuses_a_clip_that_overlaps_its_successor_or_its_position() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let placed = second_at(&mut ids, 1)?;
        track.add_clip(placed.clone())?;
        let mut early = second_at(&mut ids, 0)?;
        early.position = Timecode::new(1, 1_000)?;
        let track_id = track.id();
        let overlap = |b: ClipId| Error::Overlap {
            track: track_id,
            a: placed.id,
            b,
        };
        assert_eq!(track.add_clip(early.clone()), Err(overlap(early.id)));
        let same = second_at(&mut ids, 1)?;
        assert_eq!(track.add_clip(same.clone()), Err(overlap(same.id)));
        Ok(())
    }

    #[test]
    fn add_clip_refuses_a_clip_whose_end_leaves_the_type() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let mut clip = second_at(&mut ids, 0)?;
        clip.position = Timecode::new(i64::MAX, 1)?;
        assert_eq!(
            track.add_clip(clip.clone()),
            Err(Error::Overflow {
                operation: Operation::Add(clip.position, Timecode::new(1, 1)?),
            })
        );
        Ok(())
    }

    #[test]
    fn add_clip_refuses_a_clip_at_zero_speed() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let mut frozen = second_at(&mut ids, 0)?;
        frozen.speed = Ratio::new(0, 1)?;
        assert_eq!(track.add_clip(frozen), Err(Error::ZeroSpeed));
        assert!(track.clips().is_empty(), "rien n'est écrit sur refus");
        Ok(())
    }

    #[test]
    fn remove_clip_at_gives_the_clip_back_and_keeps_the_others() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (3, 1)])?;
        assert_eq!(
            track.remove_clip_at(clips[1].position),
            Some(clips[1].clone())
        );
        let kept: Vec<_> = track.clips().values().cloned().collect();
        assert_eq!(kept, [clips[0].clone(), clips[2].clone()]);
        assert_eq!(
            track.remove_clip_at(clips[1].position),
            None,
            "un retrait ne se rejoue pas"
        );
        assert_eq!(
            track.remove_clip_at(Timecode::new(7, 2)?),
            None,
            "un instant dans un clip n'est pas son début"
        );
        assert_eq!(track.clips().len(), 2, "un retrait refusé ne change rien");
        track.check_invariants()
    }

    #[test]
    fn remove_clip_takes_the_transitions_on_both_of_its_cuts() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1), (3, 1)])?;
        let fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        for at in [1, 2, 3] {
            track.set_transition(Timecode::new(at, 1)?, fade.clone())?;
        }
        assert_eq!(
            track.remove_clip_at(clips[1].position),
            Some(clips[1].clone())
        );
        assert_eq!(
            track.transition_at(Timecode::new(1, 1)?),
            None,
            "à son début"
        );
        assert_eq!(track.transition_at(Timecode::new(2, 1)?), None, "à sa fin");
        assert_eq!(
            track.transition_at(Timecode::new(3, 1)?),
            Some(&fade),
            "la coupe entre les deux autres clips reste"
        );
        track.check_invariants()
    }

    #[test]
    fn remove_clip_at_the_edge_of_the_track_leaves_the_other_transitions() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1)])?;
        let fade = Transition {
            kind: TransitionKind::DipToBlack,
            duration: Timecode::new(1, 4)?,
        };
        track.set_transition(Timecode::new(1, 1)?, fade.clone())?;
        track.set_transition(Timecode::new(2, 1)?, fade.clone())?;
        assert!(track.remove_clip_at(clips[0].position).is_some());
        assert_eq!(track.transition_at(Timecode::new(1, 1)?), None);
        assert_eq!(track.transition_at(Timecode::new(2, 1)?), Some(&fade));
        assert!(track.remove_clip_at(clips[2].position).is_some());
        assert!(track.transitions.is_empty());
        track.check_invariants()
    }
}
