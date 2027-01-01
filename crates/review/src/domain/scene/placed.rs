//! Combien de temps un média déposé sur une piste occupe (SV-401).
//!
//! Un média animé se pose entier. Une image fixe n'a pas de durée à
//! elle : le serveur lui prête vingt-quatre heures, qui bornent sa source
//! sans rien dire de ce qu'on veut voir, et la poser entière couvrirait
//! le montage d'un jour d'image. Elle se pose pour [`STILL_SECONDS`],
//! comme la durée d'image fixe par défaut de Premiere ; on l'allonge
//! ensuite en la rognant.
//!
//! Une image se reconnaît à l'extension de son fichier, celle que la
//! bibliothèque range sous « Images » : la page des médias ne dit pas le
//! conteneur, et la durée seule ne distingue pas un logo d'un long plan.

use svarog_timeline::{FrameRate, Timecode};

use super::Medium;

/// Ce qu'une image fixe déposée occupe, en secondes.
pub const STILL_SECONDS: i64 = 5;

/// Les extensions d'une image fixe, en minuscules.
const STILLS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];

impl Medium {
    /// La durée qu'un dépôt de ce média pose, en trames entières de
    /// `rate` : le média entier, ou [`STILL_SECONDS`] d'une image fixe ;
    /// `None` si elle ne s'écrit pas en trames.
    #[must_use]
    pub fn placed(&self, rate: FrameRate) -> Option<Timecode> {
        let whole = if self.is_still() {
            Timecode::new(STILL_SECONDS, 1).ok()?.min(self.duration)
        } else {
            self.duration
        };
        let frames = whole.frame_containing(rate).ok()?;
        Timecode::from_frames(frames, rate).ok()
    }

    /// Ce média est-il une image fixe, à l'extension de son fichier, ou à
    /// la sortie de son générateur (SV-513) ?
    fn is_still(&self) -> bool {
        if let Some(made) = &self.generated {
            return made.output == "image";
        }
        self.name
            .as_deref()
            .and_then(|name| name.rsplit_once('.'))
            .is_some_and(|(_, extension)| STILLS.contains(&extension.to_lowercase().as_str()))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn medium(name: &str, seconds: i64) -> Result<Medium, Box<dyn StdError>> {
        Ok(Medium {
            id: "m1".to_owned(),
            name: Some(name.to_owned()),
            duration: Timecode::new(seconds, 1)?,
            generated: None,
            steadying: Vec::new(),
            nested: None,
            progress: None,
            content: None,
        })
    }

    /// Tue : un logo posé pour sa durée nominale de vingt-quatre heures.
    #[test]
    fn a_still_image_is_placed_for_five_seconds() -> TestResult {
        let logo = medium("Logo.PNG", 86_400)?;
        assert_eq!(logo.placed(FrameRate::FPS_25), Some(Timecode::new(5, 1)?));
        Ok(())
    }

    #[test]
    fn a_moving_medium_is_placed_whole() -> TestResult {
        let shot = medium("plan.mp4", 12)?;
        assert_eq!(shot.placed(FrameRate::FPS_25), Some(Timecode::new(12, 1)?));
        Ok(())
    }
}
