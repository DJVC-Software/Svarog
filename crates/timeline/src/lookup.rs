//! Ce qu'on lit sur une piste : le clip sous un instant, le clip qu'un
//! instant traverse, les clips d'un intervalle, celui qui bloque une place.
//!
//! Tous partent du `BTreeMap` indexé par instant de début : le dernier
//! clip qui commence au plus tard à `t` se trouve en O(log n), et comme les
//! clips sont disjoints, c'est le seul qui puisse contenir `t`.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::ClipId;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::track::{Track, stored_range};

impl Track {
    /// Clip qui joue à l'instant `at`, s'il y en a un.
    ///
    /// O(log n) : une recherche dans le `BTreeMap`, puis une comparaison avec
    /// la borne de fin du seul candidat.
    #[must_use]
    pub fn clip_at(&self, at: Timecode) -> Option<&Clip> {
        let (_, clip) = self.clips().range(..=at).next_back()?;
        stored_range(clip).contains(at).then_some(clip)
    }

    /// Clip que l'instant `at` traverse : il joue en `at` sans y commencer
    /// ni y finir. C'est celui qu'une coupe en `at` scinde en deux moitiés
    /// non vides.
    ///
    /// # Errors
    ///
    /// [`Error::AtBoundary`] si `at` est le début ou la fin d'un clip — sur
    /// une coupe entre deux clips, l'entrant est nommé ;
    /// [`Error::NoClipAt`] si aucun clip ne joue en `at`.
    pub(crate) fn clip_around(&self, at: Timecode) -> Result<&Clip, Error> {
        let no_clip = || Error::NoClipAt {
            track: self.id(),
            at,
        };
        let (_, clip) = self.clips().range(..=at).next_back().ok_or_else(no_clip)?;
        let range = stored_range(clip);
        if range.start() == at || range.end() == at {
            return Err(Error::AtBoundary { clip: clip.id, at });
        }
        if !range.contains(at) {
            return Err(no_clip());
        }
        Ok(clip)
    }

    /// Clips qui partagent au moins un instant avec `range`, par instant de
    /// début croissant.
    ///
    /// O(log n + k) pour `k` clips rendus.
    pub fn clips_in(&self, range: TimeRange) -> impl Iterator<Item = &Clip> {
        // Un seul clip peut commencer avant `range` et y entrer : le dernier
        // qui commence au plus tard à `range.start`. S'il finit avant, le
        // filtre l'écarte ; tous les autres candidats commencent dans `range`.
        let from = self
            .clips()
            .range(..=range.start())
            .next_back()
            .map_or(range.start(), |(position, _)| *position);
        self.clips()
            .range(from..range.end())
            .map(|(_, clip)| clip)
            .filter(move |clip| stored_range(clip).overlaps(&range))
    }

    /// Le clip, autre que `except`, qui partage un instant avec `range` :
    /// sans ripple, il bloque la borne étendue ou le clip déplacé jusque
    /// là, dont `except` est l'identifiant.
    pub(crate) fn blocking(&self, range: TimeRange, except: ClipId) -> Option<ClipId> {
        self.clips_in(range)
            .map(|clip| clip.id)
            .find(|&id| id != except)
    }
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::IdGen;
    use crate::ratio::Ratio;
    use crate::track::TrackKind;

    use super::*;

    type TestResult = Result<(), Error>;

    /// Clip d'une seconde, source depuis zéro, posé à `at` secondes.
    fn second_at(ids: &mut IdGen, at: i64) -> Result<Clip, Error> {
        let one = Timecode::new(1, 1)?;
        Ok(Clip {
            id: ids.fresh()?,
            media: ids.fresh()?,
            source: TimeRange::new(Timecode::new(0, 1)?, one)?,
            position: Timecode::new(at, 1)?,
            speed: Ratio::default(),
            enabled: true,
            volume: crate::Volume::UNITY,
            fade_in: crate::Timecode::ZERO,
            fade_out: crate::Timecode::ZERO,
            pan: crate::Pan::CENTER,
            effects: crate::ClipEffects::NEUTRAL,
            transform: crate::Transform::IDENTITY,
            color: crate::ColorGrade::NEUTRAL,
            motion: crate::Motion::STILL,
            video_effects: crate::VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: crate::Stabilization::OFF,
        })
    }

    /// `[0, 1)`, `[1, 2)` et `[3, 4)` : deux clips adjacents, puis un trou.
    fn track_with_a_gap() -> Result<(Track, [Clip; 3]), Error> {
        let mut ids = IdGen::new();
        let mut track = Track::new(ids.fresh()?, TrackKind::Video, "V1");
        let clips = [
            second_at(&mut ids, 0)?,
            second_at(&mut ids, 1)?,
            second_at(&mut ids, 3)?,
        ];
        for clip in clips.clone() {
            track.add_clip(clip)?;
        }
        Ok((track, clips))
    }

    fn at(track: &Track, num: i64, den: u32) -> Result<Option<Clip>, Error> {
        Ok(track.clip_at(Timecode::new(num, den)?).cloned())
    }

    fn within(track: &Track, start: (i64, u32), duration: (i64, u32)) -> Result<Vec<Clip>, Error> {
        let range = TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )?;
        Ok(track.clips_in(range).cloned().collect())
    }

    #[test]
    fn clip_at_finds_the_clip_under_an_instant_and_nothing_in_a_gap() -> TestResult {
        let (track, [first, second, third]) = track_with_a_gap()?;
        assert_eq!(at(&track, 0, 1)?, Some(first.clone()));
        assert_eq!(at(&track, 999, 1_000)?, Some(first));
        assert_eq!(
            at(&track, 1, 1)?,
            Some(second),
            "adjacent : la fin de l'un est le début de l'autre"
        );
        assert_eq!(at(&track, 7, 2)?, Some(third));
        assert_eq!(at(&track, 5, 2)?, None, "dans le trou");
        Ok(())
    }

    #[test]
    fn clip_at_is_none_before_the_first_and_from_the_end_of_the_last() -> TestResult {
        let (track, _) = track_with_a_gap()?;
        assert_eq!(at(&track, -1, 48_000)?, None);
        assert_eq!(at(&track, 4, 1)?, None, "la fin est exclue");
        assert_eq!(at(&track, 100, 1)?, None);
        let mut ids = IdGen::new();
        let empty = Track::new(ids.fresh()?, TrackKind::Audio, "A1");
        assert_eq!(at(&empty, 0, 1)?, None);
        Ok(())
    }

    #[test]
    fn clip_around_finds_the_clip_an_instant_crosses() -> TestResult {
        let (track, [first, second, third]) = track_with_a_gap()?;
        assert_eq!(track.clip_around(Timecode::new(1, 2)?)?, &first);
        assert_eq!(track.clip_around(Timecode::new(1_999, 1_000)?)?, &second);
        assert_eq!(track.clip_around(Timecode::new(7, 2)?)?, &third);
        Ok(())
    }

    #[test]
    fn clip_around_refuses_a_bound_naming_the_clip_that_starts_there() -> TestResult {
        let (track, [first, second, third]) = track_with_a_gap()?;
        let boundary = |clip: &Clip, at: Timecode| Err(Error::AtBoundary { clip: clip.id, at });
        let at = |num| Timecode::new(num, 1);
        assert_eq!(track.clip_around(at(0)?), boundary(&first, at(0)?), "début");
        assert_eq!(
            track.clip_around(at(1)?),
            boundary(&second, at(1)?),
            "la coupe : fin de l'un, début de l'autre, l'entrant est nommé"
        );
        assert_eq!(
            track.clip_around(at(2)?),
            boundary(&second, at(2)?),
            "fin, trou après"
        );
        assert_eq!(
            track.clip_around(at(4)?),
            boundary(&third, at(4)?),
            "fin du dernier"
        );
        assert_eq!(
            track.clip_around(at(0)?).map_err(|error| error.to_string()),
            Err("clip ClipId(1) : 0/1 s est une borne".to_owned())
        );
        Ok(())
    }

    #[test]
    fn clip_around_refuses_an_instant_where_no_clip_plays() -> TestResult {
        let (track, _) = track_with_a_gap()?;
        let no_clip = |at| {
            Err(Error::NoClipAt {
                track: track.id(),
                at,
            })
        };
        for (num, den) in [(-1, 48_000), (5, 2), (9, 2), (100, 1)] {
            let at = Timecode::new(num, den)?;
            assert_eq!(track.clip_around(at), no_clip(at), "{at:?}");
        }
        let at = Timecode::new(5, 2)?;
        assert_eq!(
            track.clip_around(at).map_err(|error| error.to_string()),
            Err("piste TrackId(0) : aucun clip en 5/2 s".to_owned())
        );
        let mut ids = IdGen::new();
        let empty = Track::new(ids.fresh()?, TrackKind::Audio, "A1");
        assert!(matches!(empty.clip_around(at), Err(Error::NoClipAt { .. })));
        Ok(())
    }

    #[test]
    fn clips_in_excludes_the_clip_ending_at_start_and_the_one_starting_at_end() -> TestResult {
        let (track, [_, second, _]) = track_with_a_gap()?;
        assert_eq!(within(&track, (1, 1), (2, 1))?, [second]);
        Ok(())
    }

    #[test]
    fn clips_in_includes_a_clip_straddling_either_bound() -> TestResult {
        let (track, [first, second, third]) = track_with_a_gap()?;
        assert_eq!(
            within(&track, (1, 2), (1, 1))?,
            [first.clone(), second.clone()]
        );
        assert_eq!(
            within(&track, (1, 2), (3, 1))?,
            [first, second, third.clone()]
        );
        assert_eq!(within(&track, (3_999, 1_000), (1, 1))?, [third]);
        Ok(())
    }

    #[test]
    fn clips_in_a_gap_or_outside_the_track_is_empty() -> TestResult {
        let (track, _) = track_with_a_gap()?;
        assert_eq!(within(&track, (2, 1), (1, 1))?, []);
        assert_eq!(within(&track, (-5, 1), (5, 1))?, []);
        assert_eq!(within(&track, (4, 1), (1, 1))?, []);
        Ok(())
    }
}
