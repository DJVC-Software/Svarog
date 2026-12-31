//! La hauteur des sous-titres incrustés le temps d'un passage (SV-486) :
//! posée à la main, ou choisie pour éviter un sujet qui bouge.
//!
//! **Une réplique ne bouge jamais en cours de route** : elle prend la
//! hauteur du premier passage où elle commence, pour toute sa durée. Un
//! groupe du karaoké de même, par son premier mot. Hors de tout passage,
//! la marge du style.
//!
//! **La hauteur est le bas du texte**, en pour cent de la hauteur de
//! l'image depuis le haut : `90` pose le bas de la dernière ligne à 90 %.
//! Le même nombre vaut pour toutes les tailles d'image, celle du rendu
//! comme celle de la fenêtre.

use serde::{Deserialize, Serialize};

use crate::level::Level;
use crate::timecode::Timecode;

/// Le bas des sous-titres, en pour cent de la hauteur de l'image.
pub type Bottom = Level<0, 100>;

/// Une hauteur de sous-titres sur `[from, to)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CaptionHeight {
    /// Le début du passage, inclus.
    pub from: Timecode,
    /// Sa fin, exclue.
    pub to: Timecode,
    /// Le bas du texte, en pour cent de la hauteur depuis le haut.
    pub y: Bottom,
}

impl CaptionHeight {
    /// Le bas, en pour cent, de ce qui commence à `at` : celui du premier
    /// passage de `heights` qui contient `at`.
    #[must_use]
    pub fn at(heights: &[Self], at: Timecode) -> Option<i32> {
        heights
            .iter()
            .find(|height| height.from <= at && at < height.to)
            .map(|height| height.y.value())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn height(from: i64, to: i64, y: i32) -> Result<CaptionHeight, Box<dyn std::error::Error>> {
        Ok(CaptionHeight {
            from: Timecode::new(from, 1)?,
            to: Timecode::new(to, 1)?,
            y: Bottom::new(y)?,
        })
    }

    #[test]
    fn a_start_takes_the_first_passage_that_holds_it_and_none_outside() -> TestResult {
        let heights = [height(0, 2, 40)?, height(1, 4, 70)?];
        assert_eq!(CaptionHeight::at(&heights, Timecode::new(1, 1)?), Some(40));
        assert_eq!(CaptionHeight::at(&heights, Timecode::new(2, 1)?), Some(70));
        assert_eq!(CaptionHeight::at(&heights, Timecode::new(4, 1)?), None);
        Ok(())
    }

    #[test]
    fn a_height_round_trips_with_its_times_as_rationals() -> TestResult {
        let written = serde_json::to_string(&height(1, 3, 55)?)?;
        assert_eq!(written, r#"{"from":"1/1","to":"3/1","y":55}"#);
        assert_eq!(
            serde_json::from_str::<CaptionHeight>(&written)?,
            height(1, 3, 55)?
        );
        Ok(())
    }
}
