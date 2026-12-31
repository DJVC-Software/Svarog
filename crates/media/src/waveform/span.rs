//! Ce que la durée borne, avant tout processus : la plage lue, et la
//! capture de stdout.
//!
//! La capture est bornée à ce que la durée annonce — durée × 48 000 × 4
//! octets — plus [`MARGIN_BYTES`] : ffmpeg ne rend pas plus
//! d'échantillons que de temps, à l'arrondi près de la durée sondée (une
//! milliseconde, 48 échantillons) et à l'amorce d'un codec près (un ou deux
//! blocs AAC). Ce qui dépasserait est lu puis jeté, et signalé par
//! `platform::process`.

use std::path::Path;

use svarog_timeline::{TimeRange, Timecode};

use crate::domain::Error;

use super::command::SAMPLE_RATE;

/// Une seconde d'échantillons au-delà de ce que la durée annonce : 48 000
/// flottants, 192 Kio, des centaines de fois l'arrondi et l'amorce, et
/// rien à l'échelle d'une capture.
const MARGIN_BYTES: usize = SAMPLE_RATE as usize * 4;

/// La durée à lire — celle de la plage, sinon celle du média — une fois
/// vérifié que la plage tient dans le média.
pub(super) fn span(
    path: &Path,
    duration: Timecode,
    range: Option<TimeRange>,
) -> Result<Timecode, Error> {
    let Some(range) = range else {
        return Ok(duration);
    };
    if range.start().num() < 0 || range.end() > duration {
        return Err(Error::Unsupported {
            path: path.to_path_buf(),
            reason: format!(
                "plage [{}, {}) hors de la durée {duration}",
                range.start(),
                range.end()
            ),
        });
    }
    Ok(range.duration())
}

/// `durée × 48 000 × 4 + MARGIN_BYTES`, la durée arrondie à l'échantillon
/// supérieur.
pub(super) fn capture_limit(duration: Timecode) -> usize {
    let den = i128::from(duration.den().get());
    let ticks = i128::from(duration.num()).max(0) * i128::from(SAMPLE_RATE);
    let samples = (ticks + den - 1) / den;
    // Une durée qui ne tient pas en `usize` une fois en octets est celle
    // d'un média de plusieurs siècles : la capture est alors illimitée,
    // comme si aucune borne n'avait de sens.
    usize::try_from(samples * 4).map_or(usize::MAX, |bytes| bytes.saturating_add(MARGIN_BYTES))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Verdict de `span` sur `[start, start + duration)` d'un média de 10 s.
    fn verdict(start: (i64, u32), duration: (i64, u32)) -> Result<String, Box<dyn StdError>> {
        let range = TimeRange::new(
            Timecode::new(start.0, start.1)?,
            Timecode::new(duration.0, duration.1)?,
        )?;
        Ok(
            span(Path::new("clip.mp4"), Timecode::new(10, 1)?, Some(range)).map_or_else(
                |error| error.to_string(),
                |duration| format!("lire {duration:?}"),
            ),
        )
    }

    #[test]
    fn without_range_the_whole_duration_is_read() -> TestResult {
        let whole = span(Path::new("clip.mp4"), Timecode::new(10, 1)?, None)?;
        assert_eq!(whole, Timecode::new(10, 1)?);
        Ok(())
    }

    #[test]
    fn a_range_inside_the_duration_is_read_for_its_own_length() -> TestResult {
        assert_eq!(verdict((2, 1), (1, 1))?, "lire 1/1");
        assert_eq!(verdict((0, 1), (10, 1))?, "lire 10/1");
        Ok(())
    }

    #[test]
    fn a_range_past_the_duration_or_starting_before_zero_is_unsupported() -> TestResult {
        assert_eq!(
            verdict((9, 1), (2, 1))?,
            "média clip.mp4 non pris en charge : plage [00:00:09.000, 00:00:11.000) \
             hors de la durée 00:00:10.000"
        );
        assert_eq!(
            verdict((-1, 1), (2, 1))?,
            "média clip.mp4 non pris en charge : plage [-00:00:01.000, 00:00:01.000) \
             hors de la durée 00:00:10.000"
        );
        Ok(())
    }

    #[test]
    fn the_capture_limit_is_the_samples_of_the_duration_plus_one_second() -> TestResult {
        // 10 s : 480 000 échantillons de 4 octets, plus 48 000 de marge.
        assert_eq!(capture_limit(Timecode::new(10, 1)?), 1_920_000 + 192_000);
        // 1/3 s : 16 000 échantillons ; 1/7 s : 6 857,14…, arrondi à 6 858.
        assert_eq!(capture_limit(Timecode::new(1, 3)?), 64_000 + 192_000);
        assert_eq!(capture_limit(Timecode::new(1, 7)?), 6_858 * 4 + 192_000);
        assert_eq!(capture_limit(Timecode::new(0, 1)?), 192_000);
        Ok(())
    }
}
