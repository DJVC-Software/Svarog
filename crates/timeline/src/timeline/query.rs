//! Ce qui occupe la place, sans rien écrire : les clips sous un instant sur
//! toutes les pistes, les trous d'une seule.
//!
//! Un clip désactivé occupe sa place comme un autre : il est rendu par
//! `clips_at` et n'est pas un trou pour `gaps`. Ne retenir que les clips
//! actifs est l'affaire du rendu, par [`Timeline::segments`]. Les deux
//! lectures partent de l'index par instant de début de chaque piste
//! ([`Track::clip_at`]) ; aucune ne reconstruit d'état.

use std::cmp::max;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::{Track, stored_range};

impl Timeline {
    /// Le clip posé sous l'instant `at` sur chaque piste qui en a un, dans
    /// l'ordre d'empilement.
    ///
    /// O(p log n) pour `p` pistes.
    pub fn clips_at(&self, at: Timecode) -> impl Iterator<Item = (&Track, &Clip)> {
        self.tracks
            .iter()
            .filter_map(move |track| track.clip_at(at).map(|clip| (track, clip)))
    }

    /// Les instants de `[0, duration)` où la piste `track` ne porte aucun
    /// clip, par intervalle croissant : avant le premier clip si la piste ne
    /// commence pas à zéro, entre deux clips qui ne se touchent pas, après
    /// le dernier si une autre piste finit plus tard.
    ///
    /// C'est la timeline qui les donne, et non la piste : un trou après le
    /// dernier clip n'existe que si la timeline continue au-delà, ce que
    /// seule sa durée dit. Ce qui est posé avant zéro est coupé à zéro,
    /// comme pour [`Timeline::duration`]. O(n) pour `n` clips sur la piste.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::Overflow`] si la durée d'un trou sort de l'étendue de
    /// [`Timecode`], deux bornes dans des bases premières entre elles
    /// pouvant donner un dénominateur qui dépasse `u32`.
    pub fn gaps(&self, track: TrackId) -> Result<Vec<TimeRange>, Error> {
        let track = self.track(track).ok_or(Error::UnknownTrack { track })?;
        let mut gaps = Vec::new();
        let mut cursor = Timecode::ZERO;
        for clip in track.clips().values() {
            let range = stored_range(clip);
            if cursor < range.start() {
                gaps.push(TimeRange::between(cursor, range.start())?);
            }
            // `max` et non `range.end()` : un clip entièrement avant zéro ne
            // recule pas le curseur sous zéro.
            cursor = max(cursor, range.end());
        }
        let duration = self.duration();
        if cursor < duration {
            gaps.push(TimeRange::between(cursor, duration)?);
        }
        Ok(gaps)
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Operation;
    use crate::ids::ClipId;
    use crate::timeline::segments::tests::clip_over;
    use crate::timeline::tests::{placed, seconds_at, timeline};
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    /// `[start, end)` en secondes entières.
    fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(Timecode::new(start, 1)?, Timecode::new(end, 1)?)
    }

    fn found_at(timeline: &Timeline, at: i64) -> Result<Vec<(TrackId, ClipId)>, Error> {
        Ok(timeline
            .clips_at(Timecode::new(at, 1)?)
            .map(|(track, clip)| (track.id(), clip.id))
            .collect())
    }

    #[test]
    fn clips_at_gives_the_clip_under_the_instant_on_each_track_in_stacking_order() -> TestResult {
        let mut timeline = timeline()?;
        assert_eq!(found_at(&timeline, 0)?, [], "timeline vide");
        let (bottom, first) = placed(&mut timeline, 0, 2)?;
        placed(&mut timeline, 5, 1)?;
        let (top, _) = placed(&mut timeline, 9, 1)?;
        let mut disabled = seconds_at(&mut timeline, 1, 2)?;
        disabled.enabled = false;
        timeline.add_clip(top, disabled.clone())?;
        assert_eq!(
            found_at(&timeline, 1)?,
            [(bottom, first.id), (top, disabled.id)],
            "du fond au sommet, la piste sans clip sautée, le clip désactivé compris"
        );
        assert_eq!(
            found_at(&timeline, 2)?,
            [(top, disabled.id)],
            "la fin est exclue"
        );
        assert_eq!(found_at(&timeline, 4)?, [], "dans un trou");
        Ok(())
    }

    #[test]
    fn gaps_lie_before_between_and_after_the_clips_up_to_the_duration() -> TestResult {
        let mut timeline = timeline()?;
        let (holed, _) = placed(&mut timeline, 1, 1)?;
        let later = seconds_at(&mut timeline, 3, 1)?;
        timeline.add_clip(holed, later)?;
        let (full, _) = placed(&mut timeline, 0, 6)?;
        assert_eq!(
            timeline.gaps(holed)?,
            [span(0, 1)?, span(2, 3)?, span(4, 6)?],
            "avant le premier, entre les deux, après le dernier jusqu'à la durée"
        );
        assert_eq!(timeline.gaps(full)?, []);
        let adjacent = seconds_at(&mut timeline, 2, 1)?;
        timeline.add_clip(holed, adjacent)?;
        assert_eq!(
            timeline.gaps(holed)?,
            [span(0, 1)?, span(4, 6)?],
            "deux clips qui se touchent ne laissent rien entre eux"
        );
        Ok(())
    }

    #[test]
    fn gaps_of_an_empty_track_are_the_whole_timeline_or_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let empty = timeline.add_track(TrackKind::Audio, "A1")?;
        assert_eq!(timeline.gaps(empty)?, [], "timeline vide : durée nulle");
        placed(&mut timeline, 0, 3)?;
        assert_eq!(timeline.gaps(empty)?, [span(0, 3)?]);
        Ok(())
    }

    #[test]
    fn gaps_refuse_an_unknown_track() -> TestResult {
        let mut timeline = timeline()?;
        let unknown: TrackId = timeline.fresh()?;
        assert_eq!(
            timeline.gaps(unknown),
            Err(Error::UnknownTrack { track: unknown })
        );
        Ok(())
    }

    #[test]
    fn gaps_keep_a_disabled_clip_in_its_place() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, 2, 1)?;
        let mut disabled = seconds_at(&mut timeline, 0, 1)?;
        disabled.enabled = false;
        timeline.add_clip(track, disabled)?;
        assert_eq!(timeline.gaps(track)?, [span(1, 2)?]);
        Ok(())
    }

    #[test]
    fn gaps_cut_at_zero_what_lies_before() -> TestResult {
        let mut timeline = timeline()?;
        let (track, _) = placed(&mut timeline, -2, 1)?;
        assert_eq!(timeline.gaps(track)?, [], "tout avant zéro : durée nulle");
        let later = seconds_at(&mut timeline, 1, 1)?;
        timeline.add_clip(track, later)?;
        assert_eq!(
            timeline.gaps(track)?,
            [span(0, 1)?],
            "le trou commence à zéro, pas à la fin du clip d'avant"
        );
        let straddling = seconds_at(&mut timeline, -1, 1)?;
        timeline.add_clip(track, straddling)?;
        assert_eq!(timeline.gaps(track)?, [span(0, 1)?]);
        let across = seconds_at(&mut timeline, 3, 1)?;
        timeline.add_clip(track, across)?;
        assert_eq!(timeline.gaps(track)?, [span(0, 1)?, span(2, 3)?]);
        Ok(())
    }

    #[test]
    fn gaps_report_an_overflow_between_two_incommensurable_bounds() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : la durée du trou
        // [1/65536, 2/65537) a un dénominateur qui dépasse u32.
        let mut timeline = timeline()?;
        let fine = Timecode::new(1, 65_536)?;
        let coarse = Timecode::new(2, 65_537)?;
        let track = timeline.add_track(TrackKind::Video, "V1")?;
        let short = clip_over(&mut timeline, TimeRange::new(Timecode::new(0, 1)?, fine)?)?;
        // Les deux bornes sont hors trame par construction — c'est le
        // sujet du test —, et `add_clip` les refuserait (SV-266) :
        // elles s'écrivent par la pose interne, comme un fichier relu
        // sans ses règles.
        timeline.place(track, short)?;
        let long = clip_over(&mut timeline, TimeRange::new(coarse, Timecode::new(1, 1)?)?)?;
        timeline.place(track, long)?;
        let operation = Operation::Sub(coarse, fine);
        assert_eq!(timeline.gaps(track), Err(Error::Overflow { operation }));
        Ok(())
    }
}
