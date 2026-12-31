//! Le sens d'un clip (SV-428) : à l'envers, le début du clip sur la piste
//! joue la fin de sa source. Une coupe ou un rognage gardent ce qui joue à
//! chaque instant qui reste, et la part de source qu'ils retirent est donc
//! du côté opposé à celui de la piste.

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::trim::Edge;

impl Clip {
    /// Les sources des deux moitiés d'une coupe dont la moitié gauche
    /// dure `left` sur la piste : `[début, coupe)` puis `[coupe, fin)` à
    /// l'endroit, l'inverse à l'envers, la coupe à `left × vitesse` du
    /// bord que la piste lit en premier.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la coupe ou une durée sort de l'étendue de
    /// [`Timecode`].
    pub(crate) fn source_halves(&self, left: Timecode) -> Result<(TimeRange, TimeRange), Error> {
        let read = left.checked_mul_ratio(self.speed)?;
        let (start, end) = (self.source.start(), self.source.end());
        if self.reverse {
            let cut = end.checked_sub(read)?;
            return Ok((
                TimeRange::between(cut, end)?,
                TimeRange::between(start, cut)?,
            ));
        }
        let cut = start.checked_add(read)?;
        Ok((
            TimeRange::between(start, cut)?,
            TimeRange::between(cut, end)?,
        ))
    }

    /// La source du clip dont la borne `edge` a bougé de `moved` dans la
    /// source : la borne de même nom à l'endroit, l'autre à l'envers, où
    /// le point d'entrée lit la fin de la source.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si une borne sort de l'étendue de [`Timecode`] ;
    /// [`Error::EmptyRange`] si rien ne reste.
    pub(crate) fn source_trimmed(&self, edge: Edge, moved: Timecode) -> Result<TimeRange, Error> {
        let (start, end) = (self.source.start(), self.source.end());
        match (edge, self.reverse) {
            (Edge::In, false) => TimeRange::between(start.checked_add(moved)?, end),
            (Edge::Out, false) => TimeRange::between(start, end.checked_add(moved)?),
            (Edge::In, true) => TimeRange::between(start, end.checked_sub(moved)?),
            (Edge::Out, true) => TimeRange::between(start.checked_sub(moved)?, end),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::media_ref::MediaRef;
    use crate::ratio::Ratio;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Un média de huit secondes.
    fn media(ids: &mut IdGen) -> Result<MediaRef, Error> {
        Ok(MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(8, 1)?,
            has_video: true,
            audio_channels: 2,
            frame_rate: None,
        })
    }

    /// Ses quatre premières secondes, posées à zéro, à l'envers.
    fn reversed(media: &MediaRef, ids: &mut IdGen) -> Result<Clip, Error> {
        let mut clip = Clip::new(ids.fresh()?, media, range(0, 4)?, Timecode::ZERO)?;
        clip.reverse = true;
        Ok(clip)
    }

    fn range(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(Timecode::new(start, 1)?, Timecode::new(end, 1)?)
    }

    #[test]
    fn a_reversed_clip_split_keeps_the_end_of_its_source_on_the_left() -> TestResult {
        let mut ids = IdGen::new();
        let media = media(&mut ids)?;
        let (left, right) = reversed(&media, &mut ids)?
            .split_at(Timecode::new(1, 1)?)?
            .ok_or("pas de coupe")?;
        assert_eq!(left.source, range(3, 4)?);
        assert_eq!(right.source, range(0, 3)?);
        assert!(left.reverse && right.reverse);
        Ok(())
    }

    #[test]
    fn a_reversed_clip_trimmed_at_its_in_point_loses_the_end_of_its_source() -> TestResult {
        let mut ids = IdGen::new();
        let media = media(&mut ids)?;
        let clip = reversed(&media, &mut ids)?;
        let shorter = clip.trimmed(Edge::In, Timecode::new(1, 1)?, &media)?;
        assert_eq!(shorter.source, range(0, 3)?);
        let mut faster = clip;
        faster.speed = Ratio::new(2, 1)?;
        let shorter = faster.trimmed(Edge::Out, Timecode::new(-1, 1)?, &media)?;
        assert_eq!(
            shorter.source,
            range(2, 4)?,
            "une seconde à 2 : deux de source"
        );
        Ok(())
    }
}
