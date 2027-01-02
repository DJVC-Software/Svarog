//! Ce qu'un écrasement touche sur la piste : les clips que l'intervalle
//! recouvre, ce qui en reste de part et d'autre, et les transitions qui y
//! survivent.
//!
//! Tout ici se lit sans rien écrire : la timeline juge le plan entier avant
//! sa première écriture, pour que rien ne soit écrit sur refus. Les clips
//! touchés viennent de [`Track::clips_in`], leurs restes de
//! [`Clip::outside`]. Une transition relie deux clips par une coupe : quand
//! l'un des deux est rogné du côté de cette coupe, la coupe disparaît et la
//! transition part avec elle ; quand il est rogné de l'autre côté, la coupe
//! reste et la transition doit encore tenir dans ce qui reste du clip, la
//! règle de [`Track::set_transition`] — sinon elle n'est ni raccourcie ni
//! retirée en silence. `split` juge ses deux moitiés par la même règle.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::ClipId;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::track::Track;
use crate::transition::Transition;

/// Un clip que l'intervalle écrasé touche et ce qui en reste hors de lui :
/// avant, après, chacun absent si le clip n'y va pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Covered {
    pub(crate) id: ClipId,
    pub(crate) before: Option<Clip>,
    pub(crate) after: Option<Clip>,
}

/// Une transition à reposer sur sa coupe une fois les clips reposés.
pub(crate) type Kept = Option<(Timecode, Transition)>;

impl Track {
    /// Les clips que `range` touche, par instant de début, avec ce qui en
    /// reste de part et d'autre.
    ///
    /// O(log n + k) pour `k` clips touchés.
    ///
    /// # Errors
    ///
    /// Ceux de [`Clip::outside`] : [`Error::Overflow`] si une borne dans la
    /// source, ou la durée d'un reste, sort de l'étendue de [`Timecode`].
    pub(crate) fn covered_by(&self, range: TimeRange) -> Result<Vec<Covered>, Error> {
        self.clips_in(range)
            .map(|clip| {
                let (before, after) = clip.outside(range)?;
                Ok(Covered {
                    id: clip.id,
                    before,
                    after,
                })
            })
            .collect()
    }

    /// La transition posée sur la coupe `cut`, si le clip de durée `max` qui
    /// la garde après l'opération la contient ; `None` s'il n'y en a pas.
    ///
    /// # Errors
    ///
    /// [`Error::TransitionTooLong`] si elle dure plus que `max`.
    pub(crate) fn transition_kept(&self, cut: Timecode, max: Timecode) -> Result<Kept, Error> {
        match self.transition_at(cut) {
            Some(transition) if max < transition.duration => {
                Err(Error::TransitionTooLong { at: cut, max })
            }
            Some(transition) => Ok(Some((cut, transition.clone()))),
            None => Ok(None),
        }
    }

    /// Les transitions des coupes qui restent aux clips touchés, à reposer
    /// après l'écrasement : celle du début d'un clip revient à son reste
    /// d'avant, celle de sa fin à son reste d'après, et chacune doit tenir
    /// dans le sien. Les autres coupes des clips touchés disparaissent, et
    /// leurs transitions avec elles.
    ///
    /// # Errors
    ///
    /// [`Error::TransitionTooLong`] nommant la coupe et la durée du reste
    /// qui ne la tient plus ; ceux de [`Clip::timeline_range`] sur un reste.
    pub(crate) fn transitions_kept(
        &self,
        covered: &[Covered],
    ) -> Result<Vec<(Timecode, Transition)>, Error> {
        let mut kept = Vec::new();
        for piece in covered {
            if let Some(before) = &piece.before {
                let range = before.timeline_range()?;
                kept.extend(self.transition_kept(range.start(), range.duration())?);
            }
            if let Some(after) = &piece.after {
                let range = after.timeline_range()?;
                kept.extend(self.transition_kept(range.end(), range.duration())?);
            }
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::IdGen;
    use crate::track::tests::tiled;
    use crate::transition::TransitionKind;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn span(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
        TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )
    }

    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    /// `[0, 2)`, `[2, 4)`, `[4, 6)`, `[6, 8)` avec un fondu d'une seconde
    /// sur chaque coupe.
    fn faded() -> Result<(Track, Vec<Clip>), Error> {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 2), (2, 2), (4, 2), (6, 2)])?;
        for at in [2, 4, 6] {
            track.set_transition(Timecode::new(at, 1)?, fade(1, 1)?)?;
        }
        Ok((track, clips))
    }

    #[test]
    fn covered_by_gives_each_touched_clip_with_what_remains_of_it() -> TestResult {
        let (track, clips) = faded()?;
        let covered = track.covered_by(span((1, 1), (4, 1))?)?;
        assert_eq!(covered.len(), 3, "[6, 8) n'est pas touché");
        let ids: Vec<ClipId> = covered.iter().map(|piece| piece.id).collect();
        assert_eq!(ids, [clips[0].id, clips[1].id, clips[2].id]);
        let first = covered[0].before.clone().ok_or("[0, 2) joue avant")?;
        assert_eq!(
            (first.id, first.source),
            (clips[0].id, span((0, 1), (1, 1))?)
        );
        assert_eq!(covered[0].after, None);
        assert_eq!(
            (covered[1].before.clone(), covered[1].after.clone()),
            (None, None),
            "recouvert"
        );
        let third = covered[2].after.clone().ok_or("[4, 6) joue après")?;
        assert_eq!(
            (third.id, third.source),
            (clips[2].id, span((1, 1), (1, 1))?)
        );
        assert_eq!(third.position, Timecode::new(5, 1)?, "rien ne bouge");
        assert_eq!(covered[2].before, None);
        let inside = track.covered_by(span((1, 2), (1, 1))?)?;
        assert_eq!(inside.len(), 1, "dans un seul clip");
        assert_eq!(inside[0].id, clips[0].id);
        assert_eq!(
            inside[0].before.clone().map(|clip| clip.source),
            Some(span((0, 1), (1, 2))?)
        );
        assert_eq!(
            inside[0].after.clone().map(|clip| clip.source),
            Some(span((3, 2), (1, 2))?)
        );
        assert_eq!(
            track.covered_by(span((8, 1), (1, 1))?)?,
            [],
            "après le dernier"
        );
        Ok(())
    }

    #[test]
    fn transitions_kept_are_those_of_the_cuts_that_remain_and_must_still_fit() -> TestResult {
        let (track, _) = faded()?;
        let cut = |num| Timecode::new(num, 1);
        let kept = track.transitions_kept(&track.covered_by(span((3, 1), (2, 1))?)?)?;
        assert_eq!(
            kept,
            [(cut(2)?, fade(1, 1)?), (cut(6)?, fade(1, 1)?)],
            "[2, 3) et [5, 6) gardent leur coupe et durent encore 1 s ; celle en 4 disparaît"
        );
        let kept = track.transitions_kept(&track.covered_by(span((1, 1), (2, 1))?)?)?;
        assert_eq!(kept, [(cut(4)?, fade(1, 1)?)], "[3, 4) garde sa coupe en 4");
        let kept = track.transitions_kept(&track.covered_by(span((3, 1), (3, 1))?)?)?;
        assert_eq!(
            kept,
            [(cut(2)?, fade(1, 1)?)],
            "la coupe en 6 part avec [4, 6)"
        );
        let refused = track.transitions_kept(&track.covered_by(span((5, 2), (1, 1))?)?);
        assert_eq!(
            refused,
            Err(Error::TransitionTooLong {
                at: cut(2)?,
                max: Timecode::new(1, 2)?,
            }),
            "[2, 5/2) ne tient plus le fondu d'une seconde"
        );
        let kept = track.transitions_kept(&track.covered_by(span((1, 1), (5, 1))?)?)?;
        assert_eq!(kept, [], "tout ce qui est touché perd ses coupes");
        Ok(())
    }
}
