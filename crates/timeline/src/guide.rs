//! Le passage à recopier dans l'application (SV-485).
//!
//! Une piste guide porte un son tendance qui ne part pas au rendu : il
//! sera posé dans `TikTok`, qui le joue dès le début de la vidéo, à partir
//! du passage qu'on y choisit. Pour que ses temps tombent où le montage
//! les a calés, ce passage doit commencer au point du son qui serait joué
//! à 0:00 de la timeline : le début de la source du clip guide, moins ce
//! que la source a joué avant sa place.
//!
//! Le premier clip actif de la piste le donne : l'application joue le son
//! d'un seul tenant, et ce qui suit dans la piste n'y change rien.
//!
//! **Au dixième de seconde**, `m:ss.d`, la précision que le sélecteur de
//! passage de l'application laisse régler, arrondi au plus proche.

use std::fmt;

use crate::error::Error;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;

/// L'instant du son où prendre le passage, au dixième de seconde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passage {
    /// L'instant exact, dans la source.
    start: Timecode,
}

impl Passage {
    /// Le passage d'un clip qui lit sa source de `source` à la vitesse
    /// `speed`, posé en `position` sur la timeline ; `None` si le son
    /// commencerait avant son propre début, le clip posé plus loin que sa
    /// source n'a de son avant lui.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si le calcul sort de l'étendue des instants.
    pub fn of(source: Timecode, position: Timecode, speed: Ratio) -> Result<Option<Self>, Error> {
        let before = position.checked_mul_ratio(speed)?;
        let start = source.checked_sub(before)?;
        Ok((start.num() >= 0).then_some(Self { start }))
    }

    /// L'instant exact du passage dans la source.
    #[must_use]
    pub const fn start(self) -> Timecode {
        self.start
    }

    /// Ce que la fenêtre et l'agent recopient : « dans `TikTok`, choisis le
    /// passage qui commence à 0:12.4 ».
    #[must_use]
    pub fn sentence(self) -> String {
        format!("dans TikTok, choisis le passage qui commence à {self}")
    }
}

impl fmt::Display for Passage {
    /// `m:ss.d`, au dixième le plus proche.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let den = i128::from(self.start.den().get());
        let tenths = (i128::from(self.start.num()) * 20 + den) / (2 * den);
        let (minutes, rest) = (tenths / 600, tenths % 600);
        write!(f, "{minutes}:{:02}.{}", rest / 10, rest % 10)
    }
}

impl Timeline {
    /// Le passage que la piste guide `track` demande, d'après son premier
    /// clip actif ; `None` si elle n'est pas guide, sans clip actif, ou
    /// si ce clip commence trop loin pour sa source.
    ///
    /// # Errors
    ///
    /// Ceux de [`Passage::of`].
    pub fn guide_passage(&self, track: &Track) -> Result<Option<Passage>, Error> {
        if !track.guide {
            return Ok(None);
        }
        let Some(clip) = track.clips().values().find(|clip| clip.enabled) else {
            return Ok(None);
        };
        Passage::of(clip.source.start(), clip.position, clip.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(source: (i64, u32), position: (i64, u32)) -> Result<Option<String>, Error> {
        let (source, position) = (
            Timecode::new(source.0, source.1)?,
            Timecode::new(position.0, position.1)?,
        );
        let found = Passage::of(source, position, Ratio::default())?;
        Ok(found.map(|passage| passage.to_string()))
    }

    #[test]
    fn a_guide_read_from_twelve_point_four_seconds_says_0_12_4() -> Result<(), Error> {
        assert_eq!(passage((62, 5), (0, 1))?.as_deref(), Some("0:12.4"));
        let source = Timecode::new(62, 5)?;
        let found = Passage::of(source, Timecode::ZERO, Ratio::default())?;
        let said = found.map(Passage::sentence);
        assert_eq!(
            said.as_deref(),
            Some("dans TikTok, choisis le passage qui commence à 0:12.4")
        );
        Ok(())
    }

    #[test]
    fn a_guide_placed_later_starts_its_passage_that_much_earlier() -> Result<(), Error> {
        assert_eq!(passage((75, 1), (3, 2))?.as_deref(), Some("1:13.5"));
        assert_eq!(passage((1, 1), (2, 1))?, None, "avant le début du son");
        Ok(())
    }

    #[test]
    fn the_passage_rounds_to_the_nearest_tenth() -> Result<(), Error> {
        assert_eq!(passage((1_249, 100), (0, 1))?.as_deref(), Some("0:12.5"));
        assert_eq!(passage((1_244, 100), (0, 1))?.as_deref(), Some("0:12.4"));
        assert_eq!(passage((5_999, 100), (0, 1))?.as_deref(), Some("1:00.0"));
        Ok(())
    }
}
