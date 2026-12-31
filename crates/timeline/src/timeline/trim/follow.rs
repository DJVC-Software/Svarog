//! Ce que fait ce qui suit le clip rogné, avec ripple : il recule de ce
//! que le clip gagne, ou avance en refermant ce qu'il perd.
//!
//! Ce sont les deux pas des autres ripples, jugés et écrits par les mêmes
//! chemins. Un clip qui s'allonge recule ce qui commence à son ancienne
//! fin ou après, comme `insert` (`timeline/shift.rs`) : ce qui recule ne
//! rattrape rien. Un clip qui raccourcit libère `[nouvelle fin, ancienne
//! fin)`, un trou que `remove` sait refermer (`track/close.rs`) : un
//! calque entièrement dedans part avec ce que le clip perd, un calque
//! qu'une borne traverse reste en place, et un calque avancé qui
//! rattraperait un calque qui reste refuse. Les clips, eux, ne rattrapent
//! rien : le clip rogné prend ou libère exactement l'écart.

use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;

/// Ce que fait ce qui commence à l'ancienne fin du clip ou après.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Follow {
    /// Recule de `by` depuis `from`, l'ancienne fin : le clip s'allonge.
    Push {
        /// L'ancienne fin du clip.
        from: Timecode,
        /// Ce que le clip gagne.
        by: Timecode,
    },
    /// Avance en refermant ce que le clip perd, `[nouvelle fin, ancienne
    /// fin)`.
    Close(TimeRange),
}

impl Follow {
    /// Ce qui suit un clip dont la fin passe de `old_end` à `new_end`.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'écart sort de l'étendue de [`Timecode`].
    pub(super) fn between(old_end: Timecode, new_end: Timecode) -> Result<Self, Error> {
        if new_end < old_end {
            Ok(Self::Close(TimeRange::between(new_end, old_end)?))
        } else {
            Ok(Self::Push {
                from: old_end,
                by: new_end.checked_sub(old_end)?,
            })
        }
    }

    /// Ce que le pas refuserait sur `track`, jugé sans rien écrire.
    ///
    /// # Errors
    ///
    /// Ceux de [`Track::plan_shift`] pour un clip qui s'allonge, de
    /// [`Track::plan_close`] pour un clip qui raccourcit.
    pub(super) fn check(self, track: &Track) -> Result<(), Error> {
        match self {
            Self::Push { from, by } => track.plan_shift(from, by).map(drop),
            Self::Close(gap) => track.plan_close(gap).map(drop),
        }
    }
}

impl Timeline {
    /// Écrit le pas sur la piste de rang `rank`, que le clip rogné a
    /// quittée : le recul de `shift` ou la fermeture de `remove`, l'index
    /// par identifiant suivant.
    ///
    /// # Errors
    ///
    /// Ce que [`Follow::check`] a jugé avant, et qui ne se produit donc
    /// plus.
    pub(super) fn follow(&mut self, rank: usize, follow: Follow) -> Result<(), Error> {
        match follow {
            Follow::Push { from, by } => self.shift_from(rank, from, by),
            Follow::Close(gap) => self.close(rank, gap),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::timeline::tests::{seconds, seconds_at, timeline};
    use crate::timeline::trim::TrimMode;
    use crate::timeline::trim::tests::{media, span, spans, track_mut, track_of, trim};
    use crate::track::TrackKind;
    use crate::track::tests::layer_at;
    use crate::trim::Edge;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn a_clip_that_grows_pushes_what_follows_and_one_that_shrinks_closes_what_it_loses()
    -> TestResult {
        assert_eq!(
            Follow::between(seconds(5)?, seconds(7)?)?,
            Follow::Push {
                from: seconds(5)?,
                by: seconds(2)?,
            }
        );
        assert_eq!(
            Follow::between(seconds(5)?, seconds(3)?)?,
            Follow::Close(span(3, 5)?)
        );
        Ok(())
    }

    #[test]
    fn trim_ripple_takes_the_layers_under_what_the_clip_loses_and_keeps_those_a_bound_crosses()
    -> TestResult {
        let mut timeline = timeline()?;
        let track = timeline.add_track(TrackKind::Text, "T")?;
        let clip = seconds_at(&mut timeline, 0, 4)?;
        let media = media(clip.media, 6)?;
        timeline.add_clip(track, clip.clone())?;
        for (at, seconds) in [(1, 2), (3, 1), (5, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, track)?.add_layer(layer)?;
        }
        timeline.trim(clip.id, trim(Edge::Out, -2, TrimMode::Ripple)?, &media)?;
        let layers: Vec<TimeRange> = track_of(&timeline, track)?
            .layers()
            .map(|layer| layer.range)
            .collect();
        assert_eq!(
            layers,
            [span(1, 3)?, span(3, 4)?],
            "[3, 4) part avec [2, 4), [1, 3) que le début traverse reste, [5, 6) avance de 2 s"
        );
        assert_eq!(spans(&timeline, track)?, [span(0, 2)?]);
        timeline.check_invariants()
    }
}
