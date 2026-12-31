//! Les fondus du son d'un clip (SV-391) : leur règle, et ce qu'ils
//! deviennent quand le clip change de durée.
//!
//! Un fondu est une durée de piste, non de source : c'est ce que
//! l'humain entend, et une vitesse ne le change pas. La règle est
//! unique — chacun positif ou nul, leur somme au plus la durée du clip
//! sur la piste — et se juge à la pose ([`Track::add_clip`](crate::Track)),
//! le seul passage de tout clip qui entre sur une piste, relu ou monté.
//!
//! **Raccourcir borne, changer la vitesse refuse.** Un rognage ou une
//! découpe ôte la part de clip où un fondu tombait : le fondu du côté
//! qui bouge se raccourcit d'autant, celui de l'autre côté reste tant
//! qu'il tient. La vitesse, elle, est refusée quand les fondus ne
//! tiendraient plus, comme pour la transition du début (`playback.rs`) :
//! son inverse remet la vitesse sans rien savoir des fondus, et un fondu
//! raccourci ne reviendrait pas.

use crate::clip::Clip;
use crate::error::Error;
use crate::timecode::Timecode;
use crate::trim::Edge;

impl Clip {
    /// Vérifie que les fondus du clip tiennent dans sa durée sur la piste.
    ///
    /// # Errors
    ///
    /// [`Error::FadesTooLong`] si un fondu est négatif ou si leur somme
    /// dépasse la durée ; [`Error::ZeroSpeed`] ou [`Error::Overflow`] si
    /// le clip n'a pas d'intervalle sur la piste.
    pub(crate) fn check_fades(&self) -> Result<(), Error> {
        let max = self.timeline_range()?.duration();
        let negative = self.fade_in.num() < 0 || self.fade_out.num() < 0;
        if negative || max < self.fade_in.checked_add(self.fade_out)? {
            return Err(Error::FadesTooLong { clip: self.id, max });
        }
        Ok(())
    }

    /// Le clip dont la borne `moved` vient de bouger, ses fondus ramenés
    /// dans sa durée : celui de l'autre côté gardé tant qu'il tient, celui
    /// du côté `moved` raccourci de ce qui manque.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroSpeed`] ou [`Error::Overflow`] si le clip n'a pas
    /// d'intervalle sur la piste.
    pub(crate) fn with_fades_bounded(self, moved: Edge) -> Result<Self, Error> {
        let duration = self.timeline_range()?.duration();
        let (kept, cut) = match moved {
            Edge::In => (self.fade_out, self.fade_in),
            Edge::Out => (self.fade_in, self.fade_out),
        };
        let kept = kept.min(duration);
        let cut = cut.min(duration.checked_sub(kept)?).max(Timecode::ZERO);
        let (fade_in, fade_out) = match moved {
            Edge::In => (cut, kept),
            Edge::Out => (kept, cut),
        };
        Ok(Self {
            fade_in,
            fade_out,
            ..self
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::media_ref::MediaRef;
    use crate::range::TimeRange;

    use super::*;

    type TestResult = Result<(), Error>;

    /// Quatre secondes de source posées à zéro, fondus de `fades` secondes.
    fn clip(fades: (i64, i64)) -> Result<Clip, Error> {
        let mut ids = IdGen::new();
        let media = MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(10, 1)?,
            has_video: false,
            audio_channels: 2,
            frame_rate: None,
        };
        let source = TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?;
        let mut clip = Clip::new(ids.fresh()?, &media, source, Timecode::ZERO)?;
        clip.fade_in = Timecode::new(fades.0, 1)?;
        clip.fade_out = Timecode::new(fades.1, 1)?;
        Ok(clip)
    }

    #[test]
    fn fades_that_fill_the_clip_exactly_are_accepted() -> TestResult {
        clip((1, 3))?.check_fades()
    }

    #[test]
    fn fades_longer_than_the_clip_together_are_refused_with_its_duration() -> TestResult {
        let long = clip((2, 3))?;
        let max = Timecode::new(4, 1)?;
        assert_eq!(
            long.check_fades(),
            Err(Error::FadesTooLong { clip: long.id, max })
        );
        Ok(())
    }

    #[test]
    fn a_negative_fade_is_refused() -> TestResult {
        let negative = clip((-1, 0))?;
        assert!(matches!(
            negative.check_fades(),
            Err(Error::FadesTooLong { .. })
        ));
        Ok(())
    }

    #[test]
    fn a_moved_out_point_shortens_the_fade_out_and_keeps_the_fade_in() -> TestResult {
        let mut shortened = clip((2, 2))?;
        shortened.source = TimeRange::new(Timecode::ZERO, Timecode::new(3, 1)?)?;
        let bounded = shortened.with_fades_bounded(Edge::Out)?;
        assert_eq!(bounded.fade_in, Timecode::new(2, 1)?);
        assert_eq!(bounded.fade_out, Timecode::new(1, 1)?);
        Ok(())
    }

    #[test]
    fn a_moved_in_point_shortens_the_fade_in_and_keeps_the_fade_out() -> TestResult {
        let mut shortened = clip((2, 2))?;
        shortened.source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
        let bounded = shortened.with_fades_bounded(Edge::In)?;
        assert_eq!(bounded.fade_in, Timecode::ZERO);
        assert_eq!(bounded.fade_out, Timecode::new(1, 1)?);
        Ok(())
    }

    #[test]
    fn fades_that_still_fit_are_left_as_they_were() -> TestResult {
        let whole = clip((1, 1))?;
        assert_eq!(whole.clone().with_fades_bounded(Edge::Out)?, whole);
        Ok(())
    }

    #[test]
    fn a_split_leaves_the_fade_in_to_the_left_half_and_the_fade_out_to_the_right() -> TestResult {
        let whole = clip((1, 2))?;
        let (left, right) = whole
            .split_at(Timecode::new(1, 1)?)?
            .ok_or(Error::ZeroDenominator)?;
        assert_eq!(
            (left.fade_in, left.fade_out),
            (Timecode::new(1, 1)?, Timecode::ZERO)
        );
        assert_eq!(
            (right.fade_in, right.fade_out),
            (Timecode::ZERO, Timecode::new(2, 1)?)
        );
        let (_, short) = whole
            .split_at(Timecode::new(3, 1)?)?
            .ok_or(Error::ZeroDenominator)?;
        assert_eq!(short.fade_out, Timecode::new(1, 1)?, "bornée par sa moitié");
        Ok(())
    }

    #[test]
    fn a_trim_that_shortens_the_clip_under_its_fades_bounds_them() -> TestResult {
        let mut ids = IdGen::new();
        let media = MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(10, 1)?,
            has_video: false,
            audio_channels: 2,
            frame_rate: None,
        };
        let whole = Clip {
            media: media.id,
            ..clip((2, 2))?
        };
        let trimmed = whole.trimmed(Edge::Out, Timecode::new(-3, 1)?, &media)?;
        assert_eq!(
            (trimmed.fade_in, trimmed.fade_out),
            (Timecode::new(1, 1)?, Timecode::ZERO)
        );
        Ok(())
    }
}
