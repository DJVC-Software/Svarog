//! Rogner un clip par une borne : le clip dont le point d'entrée ou de
//! sortie s'est déplacé, la source suivant à la vitesse près.
//!
//! La géométrie est celle de [`Clip::split_at`] : une borne qui se déplace
//! de `d` sur la piste déplace la borne correspondante de la source de
//! `d × speed`, en rationnel exact, de sorte qu'à chaque instant qui reste
//! la même trame de la même source joue. La source qui en résulte se lit
//! dans le média, `[0, durée)`, comme [`Clip::new`] l'exige : le domaine ne
//! garde pas le média, c'est l'appelant qui le passe.

use crate::clip::Clip;
use crate::error::Error;
use crate::media_ref::MediaRef;
use crate::timecode::Timecode;

/// Borne d'un clip : celle qu'un rognage déplace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Le point d'entrée : où le clip commence, sur la piste et dans la
    /// source.
    In,
    /// Le point de sortie : où il finit.
    Out,
}

impl Clip {
    /// Le clip dont la borne `edge` est déplacée de `delta` sur la piste,
    /// l'autre borne restant en place : un `In` positif ou un `Out`
    /// négatif le raccourcissent, l'inverse l'allonge. La borne
    /// correspondante de la source se déplace de `delta × speed`, exact ;
    /// un `In` déplace aussi la position, de `delta`. `media` est le média
    /// du clip : sa durée borne la source. Le fondu du côté `edge` se
    /// raccourcit s'il ne tient plus (SV-391). Un `In` décale les images
    /// clés de `delta`, qui restent ainsi sur leurs trames (SV-422).
    ///
    /// # Errors
    ///
    /// [`Error::WrongMedia`] si `media` n'est pas celui du clip ;
    /// [`Error::EmptyRange`] si la borne déplacée atteindrait ou
    /// dépasserait l'autre, ne laissant rien du clip ;
    /// [`Error::SourceExhausted`] si la source rognée commencerait avant
    /// zéro ou finirait après la durée du média ; [`Error::Overflow`] si
    /// `delta × speed`, une borne de la source ou la position sort de
    /// l'étendue de [`Timecode`].
    pub(crate) fn trimmed(
        &self,
        edge: Edge,
        delta: Timecode,
        media: &MediaRef,
    ) -> Result<Self, Error> {
        if media.id != self.media {
            return Err(Error::WrongMedia {
                clip: self.id,
                media: media.id,
                expected: self.media,
            });
        }
        let moved = delta.checked_mul_ratio(self.speed)?;
        // À l'envers, c'est l'autre borne de la source (SV-428).
        let source = self.source_trimmed(edge, moved)?;
        let earlier = |at: Timecode| at.checked_sub(delta);
        let (position, transform, video_effects) = match edge {
            Edge::In => (
                self.position.checked_add(delta)?,
                self.transform.retimed(&earlier)?,
                self.video_effects.retimed(&earlier)?,
            ),
            Edge::Out => (
                self.position,
                self.transform.clone(),
                self.video_effects.clone(),
            ),
        };
        if source.start().num() < 0 || media.duration < source.end() {
            return Err(Error::SourceExhausted {
                clip: self.id,
                media: media.id,
            });
        }
        Self {
            source,
            position,
            transform,
            video_effects,
            ..self.clone()
        }
        .with_fades_bounded(edge)
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::range::TimeRange;
    use crate::ratio::Ratio;

    use super::*;

    type TestResult = Result<(), Error>;

    fn range(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
        TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )
    }

    /// Quatre secondes de source depuis 1 s, posées à 1 s, à la vitesse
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
        };
        Ok((clip, media))
    }

    #[test]
    fn trimmed_moves_the_source_bound_by_delta_times_speed_and_the_position_for_an_in() -> TestResult
    {
        // Vitesse, borne, delta, source qui en résulte : à vitesse 1, une
        // seconde de piste vaut une seconde de source ; à 24000/1001,
        // 1001/48000 s de piste vaut une demi-seconde de source.
        let cases = [
            ((1, 1), Edge::In, (1, 1), ((2, 1), (3, 1))),
            ((1, 1), Edge::In, (-1, 1), ((0, 1), (5, 1))),
            ((1, 1), Edge::Out, (-1, 1), ((1, 1), (3, 1))),
            ((1, 1), Edge::Out, (1, 1), ((1, 1), (5, 1))),
            ((24_000, 1_001), Edge::In, (1_001, 48_000), ((3, 2), (7, 2))),
            (
                (24_000, 1_001),
                Edge::Out,
                (1_001, 48_000),
                ((1, 1), (9, 2)),
            ),
        ];
        for (speed, edge, delta, source) in cases {
            let (whole, media) = clip(&mut IdGen::new(), speed)?;
            let delta = Timecode::new(delta.0, delta.1)?;
            let trimmed = whole.trimmed(edge, delta, &media)?;
            assert_eq!(
                trimmed.source,
                range(source.0, source.1)?,
                "{speed:?} {edge:?}"
            );
            let (was, now) = (whole.timeline_range()?, trimmed.timeline_range()?);
            let (moved, fixed) = match edge {
                Edge::In => ((was.start(), now.start()), (was.end(), now.end())),
                Edge::Out => ((was.end(), now.end()), (was.start(), now.start())),
            };
            assert_eq!(moved.1, moved.0.checked_add(delta)?, "{edge:?} : la borne");
            assert_eq!(fixed.1, fixed.0, "{edge:?} : l'autre reste");
            let alike = |clip: Clip| (clip.id, clip.media, clip.speed, clip.enabled);
            assert_eq!(alike(trimmed), alike(whole));
        }
        Ok(())
    }

    #[test]
    fn trimmed_refuses_a_source_pulled_before_zero() -> TestResult {
        let (whole, media) = clip(&mut IdGen::new(), (1, 1))?;
        let refused = whole.trimmed(Edge::In, Timecode::new(-2, 1)?, &media);
        assert_eq!(
            refused,
            Err(Error::SourceExhausted {
                clip: whole.id,
                media: media.id
            }),
            "la source commence à 1 s : deux secondes plus tôt est avant zéro"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(1) : la source sort du média MediaId(0)".to_owned())
        );
        let (whole, media) = clip(&mut IdGen::new(), (2, 1))?;
        assert!(
            whole
                .trimmed(Edge::In, Timecode::new(-1, 2)?, &media)
                .is_ok(),
            "jusqu'à zéro : une demi-seconde de piste à vitesse 2 vaut une seconde de source"
        );
        Ok(())
    }

    #[test]
    fn trimmed_refuses_a_source_extended_past_the_media() -> TestResult {
        let (whole, media) = clip(&mut IdGen::new(), (1, 1))?;
        assert_eq!(
            whole.trimmed(Edge::Out, Timecode::new(2, 1)?, &media),
            Err(Error::SourceExhausted {
                clip: whole.id,
                media: media.id
            }),
            "la source finit à 5 s dans un média de 6 s : deux secondes de plus le dépassent"
        );
        let (whole, media) = clip(&mut IdGen::new(), (1, 2))?;
        assert!(
            whole
                .trimmed(Edge::Out, Timecode::new(2, 1)?, &media)
                .is_ok(),
            "jusqu'à la durée : deux secondes de piste à vitesse 1/2 valent une seconde de source"
        );
        Ok(())
    }

    #[test]
    fn trimmed_refuses_a_bound_that_reaches_the_other() -> TestResult {
        let (whole, media) = clip(&mut IdGen::new(), (1, 1))?;
        assert_eq!(
            whole.trimmed(Edge::In, Timecode::new(4, 1)?, &media),
            Err(Error::EmptyRange {
                duration: Timecode::new(0, 1)?
            }),
            "l'entrée rejoint la sortie"
        );
        assert_eq!(
            whole.trimmed(Edge::Out, Timecode::new(-5, 1)?, &media),
            Err(Error::EmptyRange {
                duration: Timecode::new(-1, 1)?
            }),
            "la sortie dépasse l'entrée"
        );
        Ok(())
    }

    #[test]
    fn trimmed_refuses_a_media_that_is_not_the_clips() -> TestResult {
        let mut ids = IdGen::new();
        let (whole, media) = clip(&mut ids, (1, 1))?;
        let mut other = media;
        other.id = ids.fresh()?;
        let refused = whole.trimmed(Edge::Out, Timecode::new(-1, 1)?, &other);
        assert_eq!(
            refused,
            Err(Error::WrongMedia {
                clip: whole.id,
                media: other.id,
                expected: media.id,
            }),
            "même un rognage que le média du clip accepterait"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(1) du média MediaId(0) : MediaId(2) reçu".to_owned())
        );
        Ok(())
    }
}
