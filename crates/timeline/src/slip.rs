//! Faire glisser la source d'un clip sous sa place : le clip joue une autre
//! partie du média, au même endroit de la piste et pour la même durée.
//!
//! C'est le slip des éditeurs. `delta` est un temps de la source, pas de
//! la piste : la vitesse n'y entre pas, puisque ni la position ni la durée
//! sur la piste ne changent. La source qui en résulte se lit dans le
//! média, `[0, durée)`, comme [`Clip::new`] l'exige : le domaine ne garde
//! pas le média, c'est l'appelant qui le passe.

use crate::clip::Clip;
use crate::error::Error;
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::timecode::Timecode;

impl Clip {
    /// Le clip dont la source commence `delta` plus loin dans le média,
    /// même durée, même position, même vitesse. `media` est le média du
    /// clip : sa durée borne la source.
    ///
    /// # Errors
    ///
    /// [`Error::WrongMedia`] si `media` n'est pas celui du clip ;
    /// [`Error::SourceExhausted`] si la source glissée commencerait avant
    /// zéro ou finirait après la durée du média ; [`Error::Overflow`] si
    /// une borne de la source sort de l'étendue de [`Timecode`].
    pub(crate) fn slipped(&self, delta: Timecode, media: &MediaRef) -> Result<Self, Error> {
        if media.id != self.media {
            return Err(Error::WrongMedia {
                clip: self.id,
                media: media.id,
                expected: self.media,
            });
        }
        let start = self.source.start().checked_add(delta)?;
        let source = TimeRange::new(start, self.source.duration())?;
        if start.num() < 0 || media.duration < source.end() {
            return Err(Error::SourceExhausted {
                clip: self.id,
                media: media.id,
            });
        }
        Ok(Self {
            source,
            ..self.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::ratio::Ratio;

    use super::*;

    type TestResult = Result<(), Error>;

    fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
        TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )
    }

    /// Deux secondes de source depuis 1 s, posées à 1 s, à la vitesse
    /// `speed`, dans un média de six secondes.
    fn clip(ids: &mut IdGen, speed: (i64, u32)) -> Result<(Clip, MediaRef), Error> {
        let media = MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(6, 1)?,
            has_video: true,
            audio_channels: 0,
            frame_rate: None,
        };
        let clip = Clip {
            id: ids.fresh()?,
            media: media.id,
            source: range((1, 1), (2, 1))?,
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
        };
        Ok((clip, media))
    }

    #[test]
    fn slipped_moves_the_source_by_delta_whatever_the_speed_and_nothing_else() -> TestResult {
        // Vitesse, delta, source qui en résulte : le delta est un temps de
        // la source, la vitesse ne le change pas.
        let cases = [
            ((1, 1), (1, 1), ((2, 1), (2, 1))),
            ((1, 1), (-1, 1), ((0, 1), (2, 1))),
            ((2, 1), (3, 1), ((4, 1), (2, 1))),
            ((24_000, 1_001), (1_001, 48_000), ((49_001, 48_000), (2, 1))),
            ((24_000, 1_001), (-1, 48_000), ((47_999, 48_000), (2, 1))),
        ];
        for (speed, delta, source) in cases {
            let (whole, media) = clip(&mut IdGen::new(), speed)?;
            let delta = Timecode::new(delta.0, delta.1)?;
            let slipped = whole.slipped(delta, &media)?;
            assert_eq!(slipped.source, range(source.0, source.1)?, "{speed:?}");
            assert_eq!(
                slipped.timeline_range()?,
                whole.timeline_range()?,
                "{speed:?} : la place sur la piste ne change pas"
            );
            let alike = |clip: Clip| (clip.id, clip.media, clip.position, clip.speed, clip.enabled);
            assert_eq!(alike(slipped), alike(whole), "{speed:?}");
        }
        Ok(())
    }

    #[test]
    fn slipped_refuses_a_source_pulled_before_zero_or_pushed_past_the_media() -> TestResult {
        let (whole, media) = clip(&mut IdGen::new(), (1, 1))?;
        let exhausted = Error::SourceExhausted {
            clip: whole.id,
            media: media.id,
        };
        let refused = whole.slipped(Timecode::new(-2, 1)?, &media);
        assert_eq!(
            refused,
            Err(exhausted.clone()),
            "la source commence à 1 s : deux secondes plus tôt est avant zéro"
        );
        assert_eq!(
            whole.slipped(Timecode::new(-48_001, 48_000)?, &media),
            Err(exhausted.clone()),
            "à un tick sous zéro : autant"
        );
        assert_eq!(
            whole.slipped(Timecode::new(7, 2)?, &media),
            Err(exhausted),
            "la source finirait à 6,5 s dans un média de 6 s"
        );
        assert!(
            whole.slipped(Timecode::new(3, 1)?, &media).is_ok(),
            "jusqu'à la durée du média : [4, 6)"
        );
        assert!(
            whole.slipped(Timecode::new(-1, 1)?, &media).is_ok(),
            "jusqu'à zéro : [0, 2)"
        );
        Ok(())
    }

    #[test]
    fn slipped_refuses_a_media_that_is_not_the_clips() -> TestResult {
        let mut ids = IdGen::new();
        let (whole, media) = clip(&mut ids, (1, 1))?;
        let mut other = media;
        other.id = ids.fresh()?;
        assert_eq!(
            whole.slipped(Timecode::new(1, 1)?, &other),
            Err(Error::WrongMedia {
                clip: whole.id,
                media: other.id,
                expected: media.id,
            }),
            "même un glissement que le média du clip accepterait"
        );
        Ok(())
    }
}
