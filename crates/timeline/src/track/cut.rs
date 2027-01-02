//! Coupe : l'instant où un clip finit et où le suivant commence, et la
//! transition qu'elle porte.
//!
//! Une transition est indexée par l'instant de sa coupe, dans le même
//! `BTreeMap` que les clips par instant de début : le clip entrant est celui
//! qui commence à cet instant, le clip sortant, le dernier qui commence
//! avant, à condition qu'il finisse exactement là. Les deux se retrouvent en
//! O(log n), et une coupe ne porte qu'une transition. Scinder un clip
//! (SV-034) crée une coupe sans toucher aux autres : la transition reste sur
//! la sienne.

use std::cmp::min;

use crate::clip::Clip;
use crate::error::Error;
use crate::timecode::Timecode;
use crate::track::{Track, stored_range};
use crate::transition::Transition;

impl Track {
    /// Pose `transition` sur la coupe `at` et rend celle qu'elle remplace,
    /// s'il y en avait une.
    ///
    /// # Errors
    ///
    /// [`Error::NoCutAt`] si aucun clip ne commence en `at` ou si le clip
    /// précédent n'y finit pas ; [`Error::EmptyRange`] si la durée est nulle
    /// ou négative ; [`Error::TransitionTooLong`] si elle excède la durée
    /// timeline du plus court des deux clips.
    pub fn set_transition(
        &mut self,
        at: Timecode,
        transition: Transition,
    ) -> Result<Option<Transition>, Error> {
        self.check_transition(at, &transition)?;
        let previous = self.transitions.insert(at, transition);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(previous)
    }

    /// Retire la transition posée sur la coupe `at` et la rend ; `None` s'il
    /// n'y en a pas.
    pub fn remove_transition(&mut self, at: Timecode) -> Option<Transition> {
        self.transitions.remove(&at)
    }

    /// Transition posée sur la coupe `at`, s'il y en a une.
    #[must_use]
    pub fn transition_at(&self, at: Timecode) -> Option<&Transition> {
        self.transitions.get(&at)
    }

    /// La règle d'une transition en `at` : une coupe, et une durée dans
    /// `(0, durée du plus court des deux clips]`. [`Track::set_transition`]
    /// l'applique avant d'écrire, `check_invariants` la rejoue sur l'état.
    pub(super) fn check_transition(
        &self,
        at: Timecode,
        transition: &Transition,
    ) -> Result<(), Error> {
        let (outgoing, incoming) = self.cut_at(at)?;
        if transition.duration.num() <= 0 {
            return Err(Error::EmptyRange {
                duration: transition.duration,
            });
        }
        let max = longest_transition(outgoing, incoming);
        if max < transition.duration {
            return Err(Error::TransitionTooLong { at, max });
        }
        Ok(())
    }

    /// Les deux clips que la coupe `at` sépare : le sortant, qui finit en
    /// `at`, et l'entrant, qui y commence.
    pub(super) fn cut_at(&self, at: Timecode) -> Result<(&Clip, &Clip), Error> {
        let incoming = self.clips.get(&at);
        let outgoing = self.clips.range(..at).next_back().map(|(_, clip)| clip);
        match (outgoing, incoming) {
            (Some(outgoing), Some(incoming)) if stored_range(outgoing).end() == at => {
                Ok((outgoing, incoming))
            }
            _ => Err(Error::NoCutAt { track: self.id, at }),
        }
    }
}

/// La durée la plus longue d'une transition sur la coupe entre `outgoing` et
/// `incoming` : celle du plus court des deux sur la piste. `set_transition`
/// la refuse, `validate` la rapporte, `repair` y ramène.
pub(super) fn longest_transition(outgoing: &Clip, incoming: &Clip) -> Timecode {
    let (outgoing, incoming) = (stored_range(outgoing), stored_range(incoming));
    min(outgoing.duration(), incoming.duration())
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::ratio::Ratio;
    use crate::track::tests::{seconds_at, tiled, track};
    use crate::transition::TransitionKind;

    use super::*;

    type TestResult = Result<(), Error>;

    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    #[test]
    fn set_transition_on_a_cut_is_read_back_at_that_instant() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let cut = Timecode::new(1, 1)?;
        assert_eq!(track.set_transition(cut, fade(1, 2)?)?, None);
        assert_eq!(track.transition_at(cut), Some(&fade(1, 2)?));
        assert_eq!(
            track.transition_at(Timecode::new(2, 2)?),
            Some(&fade(1, 2)?),
            "la coupe se compare par valeur"
        );
        assert_eq!(track.transition_at(Timecode::new(0, 1)?), None);
        track.check_invariants()
    }

    #[test]
    fn set_transition_replaces_the_one_on_the_same_cut_and_gives_it_back() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let cut = Timecode::new(1, 1)?;
        track.set_transition(cut, fade(1, 2)?)?;
        let dip = Transition {
            kind: TransitionKind::DipToWhite,
            duration: Timecode::new(1, 4)?,
        };
        assert_eq!(track.set_transition(cut, dip.clone())?, Some(fade(1, 2)?));
        assert_eq!(track.transition_at(cut), Some(&dip));
        assert_eq!(track.transitions.len(), 1, "une coupe, une transition");
        Ok(())
    }

    #[test]
    fn set_transition_refuses_an_instant_where_no_clip_starts() -> TestResult {
        let mut ids = IdGen::new();
        let mut empty = track(&mut ids)?;
        let at = Timecode::new(0, 1)?;
        assert_eq!(
            empty.set_transition(at, fade(1, 2)?),
            Err(Error::NoCutAt {
                track: empty.id(),
                at
            })
        );
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let track_id = track.id();
        let no_cut = |at: Timecode| {
            Err(Error::NoCutAt {
                track: track_id,
                at,
            })
        };
        for (num, den) in [(0, 1), (1, 2), (2, 1), (-1, 1)] {
            let at = Timecode::new(num, den)?;
            assert_eq!(track.set_transition(at, fade(1, 2)?), no_cut(at), "{at:?}");
        }
        assert!(track.transitions.is_empty(), "rien n'est écrit sur refus");
        Ok(())
    }

    #[test]
    fn set_transition_refuses_clips_that_are_not_adjacent() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (3, 1)])?;
        let refused = track.set_transition(Timecode::new(3, 1)?, fade(1, 2)?);
        assert_eq!(
            refused,
            Err(Error::NoCutAt {
                track: track.id(),
                at: Timecode::new(3, 1)?,
            }),
            "un clip commence en 3, aucun n'y finit"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("piste TrackId(0) : aucune coupe en 3/1 s".to_owned())
        );
        assert!(
            track
                .set_transition(Timecode::new(1, 1)?, fade(1, 2)?)
                .is_err(),
            "un clip finit en 1, aucun n'y commence"
        );
        Ok(())
    }

    #[test]
    fn set_transition_refuses_a_duration_longer_than_the_shorter_clip() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 3), (3, 1), (4, 3)])?;
        let one = Timecode::new(1, 1)?;
        let refused = track.set_transition(Timecode::new(3, 1)?, fade(1_001, 1_000)?);
        assert_eq!(
            refused,
            Err(Error::TransitionTooLong {
                at: Timecode::new(3, 1)?,
                max: one,
            }),
            "l'entrant est le plus court"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("transition en 3/1 s : durée au plus 1/1 s".to_owned())
        );
        assert_eq!(
            track.set_transition(Timecode::new(4, 1)?, fade(2, 1)?),
            Err(Error::TransitionTooLong {
                at: Timecode::new(4, 1)?,
                max: one,
            }),
            "le sortant est le plus court"
        );
        assert!(track.transitions.is_empty(), "rien n'est écrit sur refus");
        assert_eq!(
            track.set_transition(Timecode::new(3, 1)?, fade(1, 1)?)?,
            None
        );
        assert_eq!(
            track.set_transition(Timecode::new(4, 1)?, fade(1, 1)?)?,
            None
        );
        assert_eq!(
            track.transitions.len(),
            2,
            "la durée du plus court est admise"
        );
        track.check_invariants()
    }

    #[test]
    fn set_transition_measures_the_clips_on_the_timeline_not_in_the_source() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        // Deux secondes de source à vitesse 2 : une seconde de piste, [0, 1).
        let mut fast = seconds_at(&mut ids, 0, 2)?;
        fast.speed = Ratio::new(2, 1)?;
        track.add_clip(fast)?;
        track.add_clip(seconds_at(&mut ids, 1, 2)?)?;
        let cut = Timecode::new(1, 1)?;
        assert_eq!(
            track.set_transition(cut, fade(3, 2)?),
            Err(Error::TransitionTooLong {
                at: cut,
                max: Timecode::new(1, 1)?,
            }),
            "la source du sortant dure 2, la piste le joue en 1"
        );
        assert_eq!(track.set_transition(cut, fade(1, 1)?)?, None);
        Ok(())
    }

    #[test]
    fn set_transition_refuses_an_empty_or_negative_duration() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let cut = Timecode::new(1, 1)?;
        for (num, den) in [(0, 1), (0, 48_000), (-1, 2)] {
            let duration = Timecode::new(num, den)?;
            assert_eq!(
                track.set_transition(cut, fade(num, den)?),
                Err(Error::EmptyRange { duration })
            );
        }
        assert!(track.transitions.is_empty(), "rien n'est écrit sur refus");
        Ok(())
    }

    #[test]
    fn remove_transition_gives_it_back_and_does_not_replay() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1)])?;
        let first = Timecode::new(1, 1)?;
        let second = Timecode::new(2, 1)?;
        track.set_transition(first, fade(1, 2)?)?;
        track.set_transition(second, fade(1, 4)?)?;
        assert_eq!(track.remove_transition(first), Some(fade(1, 2)?));
        assert_eq!(track.remove_transition(first), None);
        assert_eq!(track.transition_at(second), Some(&fade(1, 4)?));
        assert_eq!(track.clips().len(), 3, "les clips restent");
        assert_eq!(
            track.remove_transition(Timecode::new(0, 1)?),
            None,
            "rien sur un instant sans transition"
        );
        track.check_invariants()
    }
}
