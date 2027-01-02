//! Réparer une piste au plus court : ce qui ne peut pas y tenir en part,
//! rien d'autre ne bouge.
//!
//! Les clips d'abord, par instant de début : le premier posé garde tout,
//! et chaque clip qui commence avant la fin du plus tardif avant lui est
//! rogné en tête jusqu'à cette fin — la géométrie de
//! [`Clip::split_at`](crate::Clip::split_at), la même trame joue à chaque
//! instant qui reste — ou retiré s'il finit avant elle. Un seul passage
//! suffit : un clip rogné commence là où le dernier finit, et ce qui suit
//! est jugé contre lui. Les transitions ensuite, sur les clips réparés :
//! sans coupe, elles partent ; trop longues, elles sont ramenées au plus
//! court de leurs deux clips. Les calques ne sont pas touchés : un calque
//! est du texte que rogner ne raccourcit pas, le rapport nomme la paire
//! et l'appelant tranche. Tout se calcule sur une copie : sur refus, la
//! piste est intacte.

use std::cmp::max;
use std::collections::BTreeMap;

use crate::clip::Clip;
use crate::error::Error;
use crate::repair::Repair;
use crate::timecode::Timecode;
use crate::track::cut::longest_transition;
use crate::track::{Track, stored_range};
use crate::transition::Transition;

impl Track {
    /// La piste réparée et ce qui a été fait, `self` intact : ses clips
    /// sans chevauchement, ses transitions sur des coupes et dans leurs
    /// clips.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'instant de rognage d'un clip, ramené dans
    /// sa source à sa vitesse, sort de l'étendue de [`Timecode`] : rien
    /// n'est écrit.
    pub(crate) fn repaired(&self) -> Result<(Self, Vec<Repair>), Error> {
        let mut done = Vec::new();
        let mut repaired = self.clone();
        repaired.clips = self.clips_without_overlaps(&mut done)?;
        repaired.transitions = repaired.transitions_on_cuts(&mut done);
        Ok((repaired, done))
    }

    fn clips_without_overlaps(
        &self,
        done: &mut Vec<Repair>,
    ) -> Result<BTreeMap<Timecode, Clip>, Error> {
        let mut kept = BTreeMap::new();
        let mut latest_end: Option<Timecode> = None;
        for clip in self.clips.values() {
            let range = stored_range(clip);
            let placed = match latest_end {
                Some(end) if range.start() < end => self.trimmed_past(clip, end, done)?,
                _ => Some(clip.clone()),
            };
            latest_end = Some(latest_end.map_or(range.end(), |end| max(end, range.end())));
            if let Some(placed) = placed {
                kept.insert(placed.position, placed);
            }
        }
        Ok(kept)
    }

    /// `clip`, qui commence avant `end`, rogné en tête jusque-là ; `None`
    /// s'il finit avant : entièrement couvert, il est retiré.
    fn trimmed_past(
        &self,
        clip: &Clip,
        end: Timecode,
        done: &mut Vec<Repair>,
    ) -> Result<Option<Clip>, Error> {
        let Some((_, right)) = clip.split_at(end)? else {
            done.push(Repair::ClipRemoved {
                track: self.id,
                clip: clip.id,
            });
            return Ok(None);
        };
        done.push(Repair::ClipTrimmed {
            track: self.id,
            clip: clip.id,
            start: end,
        });
        Ok(Some(right))
    }

    /// Les transitions de `self` jugées sur ses clips : celles qui ont une
    /// coupe, ramenées dans leurs clips.
    fn transitions_on_cuts(&self, done: &mut Vec<Repair>) -> BTreeMap<Timecode, Transition> {
        let mut kept = BTreeMap::new();
        for (&at, transition) in &self.transitions {
            let Ok((outgoing, incoming)) = self.cut_at(at) else {
                done.push(Repair::TransitionRemoved { track: self.id, at });
                continue;
            };
            let max = longest_transition(outgoing, incoming);
            let mut placed = transition.clone();
            if max < placed.duration {
                placed.duration = max;
                done.push(Repair::TransitionShortened {
                    track: self.id,
                    at,
                    duration: max,
                });
            }
            kept.insert(at, placed);
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::range::TimeRange;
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
    fn a_valid_track_is_repaired_into_itself_with_nothing_done() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 2)])?;
        track.set_transition(Timecode::new(1, 1)?, fade(1, 2)?)?;
        let (repaired, done) = track.repaired()?;
        assert_eq!(repaired, track);
        assert_eq!(done, []);
        Ok(())
    }

    #[test]
    fn an_overlapping_clip_is_trimmed_at_its_head_to_the_latest_end_before_it() -> TestResult {
        let mut ids = IdGen::new();
        // `[0, 4)` à vitesse 1, puis `[2, 6)` à vitesse 1/2 : deux secondes
        // de piste rognées avancent la source d'une seconde.
        let (mut track, clips) = tiled(&mut ids, &[(0, 4)])?;
        let mut slow = seconds_at(&mut ids, 2, 2)?;
        slow.speed = Ratio::new(1, 2)?;
        track.clips.insert(slow.position, slow.clone());
        let (repaired, done) = track.repaired()?;
        let four = Timecode::new(4, 1)?;
        assert_eq!(
            done,
            [Repair::ClipTrimmed {
                track: track.id(),
                clip: slow.id,
                start: four,
            }]
        );
        let trimmed = repaired.clips().get(&four).ok_or(Error::NoClipAt {
            track: track.id(),
            at: four,
        })?;
        assert_eq!(
            trimmed.source,
            TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 1)?)?
        );
        assert_eq!(trimmed.timeline_range()?.end(), Timecode::new(6, 1)?);
        assert_eq!(repaired.clips().get(&clips[0].position), Some(&clips[0]));
        repaired.check_invariants()?;
        assert!(track.clips().contains_key(&slow.position), "self intact");
        Ok(())
    }

    #[test]
    fn a_clip_entirely_covered_is_removed_and_what_follows_is_judged_on_the_cover() -> TestResult {
        let mut ids = IdGen::new();
        // `[0, 5)` couvre `[1, 2)` en entier et `[4, 7)` à moitié.
        let (mut track, clips) = tiled(&mut ids, &[(0, 5)])?;
        let covered = seconds_at(&mut ids, 1, 1)?;
        let half = seconds_at(&mut ids, 4, 3)?;
        track.clips.insert(covered.position, covered.clone());
        track.clips.insert(half.position, half.clone());
        let (repaired, done) = track.repaired()?;
        let five = Timecode::new(5, 1)?;
        assert_eq!(
            done,
            [
                Repair::ClipRemoved {
                    track: track.id(),
                    clip: covered.id,
                },
                Repair::ClipTrimmed {
                    track: track.id(),
                    clip: half.id,
                    start: five,
                },
            ]
        );
        let ids_kept: Vec<_> = repaired.clips().values().map(|clip| clip.id).collect();
        assert_eq!(ids_kept, [clips[0].id, half.id]);
        repaired.check_invariants()
    }

    #[test]
    fn transitions_without_a_cut_leave_and_too_long_ones_are_shortened() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 3), (3, 1)])?;
        let cut = Timecode::new(3, 1)?;
        track.transitions.insert(cut, fade(2, 1)?);
        let nowhere = Timecode::new(1, 1)?;
        track.transitions.insert(nowhere, fade(1, 2)?);
        let (repaired, done) = track.repaired()?;
        assert_eq!(
            done,
            [
                Repair::TransitionRemoved {
                    track: track.id(),
                    at: nowhere,
                },
                Repair::TransitionShortened {
                    track: track.id(),
                    at: cut,
                    duration: Timecode::new(1, 1)?,
                },
            ]
        );
        assert_eq!(repaired.transition_at(nowhere), None);
        assert_eq!(repaired.transition_at(cut), Some(&fade(1, 1)?));
        repaired.check_invariants()
    }

    #[test]
    fn a_transition_whose_cut_the_trim_erases_leaves_with_it() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1)])?;
        let cut = Timecode::new(2, 1)?;
        track.set_transition(cut, fade(1, 2)?)?;
        // Un clip de `[1/2, 7/2)` posé derrière le dos : rogné à 1 s, il
        // couvre les deux clips de la coupe en 2 s, qui partent avec elle.
        let mut over = seconds_at(&mut ids, 0, 3)?;
        over.position = Timecode::new(1, 2)?;
        track.clips.insert(over.position, over.clone());
        let (repaired, done) = track.repaired()?;
        let removed = |clip: Clip| Repair::ClipRemoved {
            track: track.id(),
            clip: clip.id,
        };
        assert_eq!(
            done,
            [
                Repair::ClipTrimmed {
                    track: track.id(),
                    clip: over.id,
                    start: Timecode::new(1, 1)?,
                },
                removed(clips[1].clone()),
                removed(clips[2].clone()),
                Repair::TransitionRemoved {
                    track: track.id(),
                    at: cut,
                },
            ]
        );
        assert_eq!(repaired.clips().len(), 2);
        repaired.check_invariants()
    }

    #[test]
    fn repaired_leaves_an_empty_track_alone() -> TestResult {
        let track = track(&mut IdGen::new())?;
        let (repaired, done) = track.repaired()?;
        assert_eq!((repaired, done), (track, Vec::new()));
        Ok(())
    }
}
