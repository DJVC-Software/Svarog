//! Rogner un clip par un intervalle de la piste qu'un autre écrase : ce qui
//! en reste de part et d'autre, la source ajustée à la vitesse près. Le
//! rognage par une borne — le clip dont le point d'entrée ou de sortie se
//! déplace — est dans `edge`.
//!
//! La géométrie est celle de [`Clip::split_at`], appliquée aux deux bornes
//! de l'intervalle écrasé : ce qui joue avant lui est la moitié gauche de la
//! coupe à son début, ce qui joue après est la moitié droite de la coupe à
//! sa fin. Chaque reste garde le média, la vitesse et l'identifiant du clip ;
//! sa source est rognée de la durée recouverte fois la vitesse, en rationnel
//! exact, de sorte qu'à chaque instant qui reste la même trame de la même
//! source joue.

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;

mod edge;

pub use self::edge::Edge;

/// Ce qui reste d'un clip hors de l'intervalle écrasé : avant lui, après lui.
pub(crate) type Remains = (Option<Clip>, Option<Clip>);

impl Clip {
    /// Les restes du clip hors de `covered` : ce qui joue avant `covered`
    /// et ce qui joue après, chacun absent si le clip n'y va pas. Rien des
    /// deux côtés, le clip est entièrement recouvert ; les deux, il contient
    /// `covered` et se scinde. Les deux restes portent encore l'identifiant
    /// du clip : l'appelant en nomme un s'il les pose tous deux.
    ///
    /// Ne s'appelle que sur un clip que `covered` touche
    /// ([`Track::clips_in`](crate::Track::clips_in)) : un clip disjoint n'a
    /// rien à rogner, et les deux restes absents y liraient un recouvrement.
    ///
    /// # Errors
    ///
    /// Ceux de [`Clip::split_at`] : [`Error::ZeroSpeed`] ou
    /// [`Error::Overflow`] si le clip n'a pas d'intervalle sur la piste ;
    /// [`Error::Overflow`] si une borne dans la source, ou la durée d'un
    /// reste, sort de l'étendue de [`Timecode`](crate::Timecode).
    pub(crate) fn outside(&self, covered: TimeRange) -> Result<Remains, Error> {
        let before = self.split_at(covered.start())?.map(|(left, _)| left);
        let after = self.split_at(covered.end())?.map(|(_, right)| right);
        Ok((before, after))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::IdGen;
    use crate::ratio::Ratio;
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
        TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )
    }

    /// Quatre secondes de source depuis 1 s, posées à 1 s, à la vitesse
    /// `speed`.
    fn clip(speed: (i64, u32)) -> Result<Clip, Error> {
        let mut ids = IdGen::new();
        Ok(Clip {
            id: ids.fresh()?,
            media: ids.fresh()?,
            source: range((1, 1), (4, 1))?,
            position: Timecode::new(1, 1)?,
            speed: Ratio::new(speed.0, speed.1)?,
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

    #[test]
    fn covered_by_the_end_keeps_what_plays_before_with_its_source_cut_at_the_speed() -> TestResult {
        // Vitesse, début de l'écrasement, fin de la source qui reste : à
        // vitesse 1, une seconde de piste rognée retire une seconde de
        // source ; à 24000/1001, 1001/48000 s de piste après la pose lit
        // exactement une demi-seconde de source.
        let cases = [
            ((1, 1), (3, 1), (3, 1)),
            ((24_000, 1_001), (48_000 + 1_001, 48_000), (3, 2)),
            ((24_000, 1_001), (48_000 + 7, 48_000), (287, 286)),
        ];
        for (speed, at, end) in cases {
            let whole = clip(speed)?;
            let covered = TimeRange::new(Timecode::new(at.0, at.1)?, Timecode::new(10, 1)?)?;
            let (before, after) = whole.outside(covered)?;
            let before = before.ok_or("le clip joue avant l'écrasement")?;
            assert_eq!(after, None, "{speed:?} : rien ne joue après");
            assert_eq!(before.source.start(), whole.source.start(), "{speed:?}");
            assert_eq!(
                before.source.end(),
                Timecode::new(end.0, end.1)?,
                "{speed:?}"
            );
            assert_eq!(before.timeline_range()?.end(), covered.start(), "{speed:?}");
            let alike = |clip: Clip| (clip.id, clip.media, clip.position, clip.speed, clip.enabled);
            assert_eq!(alike(before), alike(whole), "{speed:?}");
        }
        Ok(())
    }

    #[test]
    fn covered_by_the_start_keeps_what_plays_after_with_its_source_advanced_at_the_speed()
    -> TestResult {
        // Vitesse, fin de l'écrasement, début de la source qui reste.
        let cases = [
            ((1, 1), (3, 1), (3, 1)),
            ((24_000, 1_001), (48_000 + 1_001, 48_000), (3, 2)),
            ((24_000, 1_001), (48_000 + 7, 48_000), (287, 286)),
        ];
        for (speed, end, start) in cases {
            let whole = clip(speed)?;
            let end = Timecode::new(end.0, end.1)?;
            let covered = TimeRange::between(Timecode::new(0, 1)?, end)?;
            let (before, after) = whole.outside(covered)?;
            let after = after.ok_or("le clip joue après l'écrasement")?;
            assert_eq!(before, None, "{speed:?} : rien ne joue avant");
            assert_eq!(
                after.source.start(),
                Timecode::new(start.0, start.1)?,
                "{speed:?}"
            );
            assert_eq!(after.source.end(), whole.source.end(), "{speed:?}");
            assert_eq!(after.position, end, "{speed:?} : rien ne bouge");
            assert_eq!(after.timeline_range()?.end(), whole.timeline_range()?.end());
            assert_eq!(
                (after.id, after.media, after.speed),
                (whole.id, whole.media, whole.speed)
            );
        }
        Ok(())
    }

    #[test]
    fn covered_in_the_middle_leaves_both_sides_that_rejoin_around_the_hole() -> TestResult {
        let whole = clip((2, 1))?;
        let covered = range((3, 2), (1, 1))?;
        let (before, after) = whole.outside(covered)?;
        let (before, after) = (
            before.ok_or("le clip joue avant")?,
            after.ok_or("le clip joue après")?,
        );
        assert_eq!(before.timeline_range()?, range((1, 1), (1, 2))?);
        assert_eq!(after.timeline_range()?, range((5, 2), (1, 2))?);
        // Une seconde de piste à vitesse 2 : deux secondes de source de moins.
        assert_eq!(before.source, range((1, 1), (1, 1))?);
        assert_eq!(after.source, range((4, 1), (1, 1))?);
        assert_eq!(before.id, after.id, "l'appelant nomme le second");
        Ok(())
    }

    #[test]
    fn covered_entirely_leaves_nothing() -> TestResult {
        let whole = clip((1, 1))?;
        assert_eq!(
            whole.outside(range((1, 1), (4, 1))?)?,
            (None, None),
            "exactement"
        );
        assert_eq!(
            whole.outside(range((0, 1), (6, 1))?)?,
            (None, None),
            "et au-delà"
        );
        let mut frozen = whole;
        frozen.speed = Ratio::new(0, 1)?;
        assert_eq!(
            frozen.outside(range((0, 1), (6, 1))?),
            Err(Error::ZeroSpeed)
        );
        Ok(())
    }
}
