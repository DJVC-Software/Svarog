//! Ce qui fait d'un passage un silence : un niveau en dessous duquel le
//! son ne compte plus, et une durée en dessous de laquelle le creux n'en
//! est pas un.
//!
//! Le niveau est en décibels par rapport à la pleine échelle (dBFS) :
//! `0` est l'amplitude maximale d'un échantillon, `−40` en est le centième
//! — le souffle d'un micro, pas une voix. C'est l'échelle de l'option
//! `noise` du filtre `silencedetect` de ffmpeg, et sa documentation prend
//! `−40dB` pour exemple. Un niveau au-dessus de zéro ne trie plus rien :
//! tout échantillon est en dessous, tout le média serait silence.
//!
//! La durée est celle de l'option `d` du même filtre. Sa valeur d'usage
//! chez ffmpeg, deux secondes, vise les pauses entre morceaux ; entre deux
//! phrases, où se posent les coupes de la localisation, une demi-seconde
//! est la respiration d'un locuteur. Le détecteur (`silences.rs`) traduit
//! les deux vers la ligne de commande.

use svarog_timeline::Timecode;

/// Seuil de silence : niveau maximal en dBFS et durée minimale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SilenceThreshold {
    db: i16,
    min_duration: Timecode,
}

/// Un niveau au-dessus de la pleine échelle, ou une durée qui n'est pas
/// strictement positive.
#[derive(Debug, thiserror::Error)]
pub enum InvalidSilenceThreshold {
    /// Le niveau dépasse 0 dBFS : tout échantillon serait un silence.
    #[error("niveau de silence {db} dB : attendu au plus 0 dB")]
    Level {
        /// Niveau refusé, en dBFS.
        db: i16,
    },
    /// La durée est nulle ou négative : un silence sans étendue n'en est
    /// pas un.
    #[error("durée minimale de silence {min_duration:?} s : attendue strictement positive")]
    MinDuration {
        /// Durée refusée.
        min_duration: Timecode,
    },
}

impl SilenceThreshold {
    /// −40 dBFS : le centième de la pleine échelle, l'exemple de la
    /// documentation de ffmpeg. En dessous, un souffle de micro ou un
    /// bruit de fond ; au-dessus, une voix, même basse.
    pub const DEFAULT_DB: i16 = -40;

    /// Niveau `db` en dBFS, au plus 0, et durée `min_duration` strictement
    /// positive.
    ///
    /// # Errors
    ///
    /// [`InvalidSilenceThreshold::Level`] au-dessus de 0 dB ;
    /// [`InvalidSilenceThreshold::MinDuration`] pour une durée nulle ou
    /// négative.
    pub fn new(db: i16, min_duration: Timecode) -> Result<Self, InvalidSilenceThreshold> {
        if db > 0 {
            return Err(InvalidSilenceThreshold::Level { db });
        }
        if min_duration.num() <= 0 {
            return Err(InvalidSilenceThreshold::MinDuration { min_duration });
        }
        Ok(Self { db, min_duration })
    }

    /// Niveau en dessous duquel un échantillon est silencieux, en dBFS.
    #[must_use]
    pub const fn db(self) -> i16 {
        self.db
    }

    /// Durée en dessous de laquelle un creux n'est pas rendu.
    #[must_use]
    pub const fn min_duration(self) -> Timecode {
        self.min_duration
    }
}

impl Default for SilenceThreshold {
    /// [`Self::DEFAULT_DB`] pendant une demi-seconde : la respiration
    /// entre deux phrases, pas la pause entre deux morceaux.
    fn default() -> Self {
        match Timecode::new(1, 2) {
            Ok(half_second) => Self {
                db: Self::DEFAULT_DB,
                min_duration: half_second,
            },
            // `new` ne refuse qu'un dénominateur nul, et celui-ci vaut 2.
            Err(_) => unreachable!("un dénominateur de 2 n'est pas nul"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le verdict sur `(db, num/den)` : le seuil accepté, ou le refus.
    fn verdict(db: i16, num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
        Ok(
            SilenceThreshold::new(db, Timecode::new(num, den)?).map_or_else(
                |error| error.to_string(),
                |threshold| {
                    format!(
                        "{} dB pendant {:?} s",
                        threshold.db(),
                        threshold.min_duration()
                    )
                },
            ),
        )
    }

    #[test]
    fn the_bounds_and_the_usual_values_are_accepted() -> TestResult {
        assert_eq!(verdict(0, 1, 1_000)?, "0 dB pendant 1/1000 s");
        assert_eq!(verdict(-40, 1, 2)?, "-40 dB pendant 1/2 s");
        assert_eq!(verdict(i16::MIN, 3_600, 1)?, "-32768 dB pendant 3600/1 s");
        Ok(())
    }

    #[test]
    fn the_default_is_minus_forty_decibels_for_half_a_second() -> TestResult {
        let threshold = SilenceThreshold::default();
        assert_eq!(threshold.db(), -40);
        assert_eq!(threshold.min_duration(), Timecode::new(500, 1_000)?);
        Ok(())
    }

    #[test]
    fn a_level_above_full_scale_is_refused() -> TestResult {
        assert_eq!(
            verdict(1, 1, 2)?,
            "niveau de silence 1 dB : attendu au plus 0 dB"
        );
        assert_eq!(
            verdict(i16::MAX, 1, 2)?,
            "niveau de silence 32767 dB : attendu au plus 0 dB"
        );
        Ok(())
    }

    #[test]
    fn a_zero_or_negative_duration_is_refused() -> TestResult {
        assert_eq!(
            verdict(-40, 0, 1)?,
            "durée minimale de silence 0/1 s : attendue strictement positive"
        );
        assert_eq!(
            verdict(-40, -1, 2)?,
            "durée minimale de silence -1/2 s : attendue strictement positive"
        );
        Ok(())
    }
}
