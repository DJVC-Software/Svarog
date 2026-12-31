//! Un bloc `-progress`, lu ligne à ligne jusqu'à `progress=`, et le
//! [`Progress`] qu'il donne.
//!
//! Ce que ffmpeg écrit (`fftools/ffmpeg.c`, `print_report`), et ce qu'on
//! en lit :
//!
//! | Clé | Valeur | Lue comme |
//! |---|---|---|
//! | `frame` | entier | trames encodées ; absente sans flux vidéo, alors 0 |
//! | `fps` | `%.2f` | cadence, exacte ; `0.00` tant que rien n'est mesuré, alors `None` |
//! | `out_time_us` | entier ou `N/A` | microsecondes ; `N/A` avant la première trame, alors 0 |
//! | `out_time_ms` | entier ou `N/A` | des microsecondes aussi, voir plus bas |
//! | `speed` | `%4.3gx` ou `N/A` | vitesse, exacte ; `N/A` tant que rien n'est mesuré, alors `None` |
//! | `progress` | `continue` ou `end` | clôt le bloc ; `end` est le dernier |
//!
//! `out_time_ms` porte des microsecondes depuis toujours : le nom est
//! faux, et ffmpeg le garde pour ne pas casser qui le lit. `out_time_us`,
//! arrivé avec ffmpeg 4.1, dit la même valeur sous son vrai nom. On lit
//! `out_time_us` ; `out_time_ms` ne sert qu'à sa place, en microsecondes,
//! pour un ffmpeg d'avant. `frame` et `fps` manquent sans flux vidéo — la
//! piste audio seule d'une localisation — et `out_time`, en `HH:MM:SS`,
//! redit `out_time_us` : il s'ignore avec le débit, la taille et les
//! trames dupliquées, qui ne disent rien de l'avancement.
//!
//! Une ligne qui n'est pas de l'UTF-8 s'ignore entière : ffmpeg n'écrit là
//! que de l'ASCII, un octet qui n'en est pas ne se lit pas, et ne fait pas
//! échouer un rendu qui, lui, avance. Une valeur illisible vaut absente.
//!
//! La cadence et la vitesse se lisent chiffre à chiffre, jamais par un
//! `f64` ([`Ratio::from_decimal`], ADR 0003) ; ffmpeg écrit la cadence en
//! `%.2f` et la vitesse en `%4.3g`, et l'exposant que `%g` prend au-delà de
//! 999 (`1e+03`), qu'un rendu n'atteint pas, est refusé comme le reste.

use svarog_timeline::{Ratio, Timecode};

use crate::domain::{Percent, Progress};

/// La base de `out_time_us`.
const MICROS_PER_SECOND: u32 = 1_000_000;

/// Les champs lus depuis le début du bloc.
#[derive(Debug, Default)]
pub(super) struct Block {
    frame: Option<u64>,
    fps: Option<Ratio>,
    out_time_us: Option<i64>,
    speed: Option<Ratio>,
}

impl Block {
    /// Lit une ligne, sans sa fin. `Some` quand elle clôt le bloc, avec
    /// `true` si c'est le dernier (`progress=end`).
    ///
    /// Clé et valeur sont prises sans leurs blancs : ffmpeg cadre la
    /// vitesse à droite (`speed= 3.5x`), et un tuyau Windows peut finir
    /// une ligne par `\r`.
    pub(super) fn read(&mut self, line: &[u8]) -> Option<bool> {
        let (key, value) = std::str::from_utf8(line).ok()?.split_once('=')?;
        let value = value.trim();
        match key.trim() {
            "frame" => self.frame = value.parse().ok(),
            "fps" => self.fps = measured(value),
            "out_time_us" => self.out_time_us = value.parse().ok(),
            "out_time_ms" => self.out_time_us = self.out_time_us.or_else(|| value.parse().ok()),
            "speed" => self.speed = value.strip_suffix('x').and_then(measured),
            "progress" => return Some(value == "end"),
            _ => {}
        }
        None
    }

    /// Le bloc clos ; le pourcentage vient de `expected`, la durée que le
    /// rendu doit atteindre, et manque sans elle.
    pub(super) fn finish(self, expected: Option<Timecode>) -> Progress {
        let out_time = micros(self.out_time_us.unwrap_or(0));
        Progress {
            frame: self.frame.unwrap_or(0),
            fps: self.fps,
            out_time,
            percent: expected.and_then(|expected| percent(out_time, expected)),
            speed: self.speed,
        }
    }
}

/// `"36.76"` → 919/25, `"1.5"` → 3/2 ; `None` pour ce qui n'est pas une
/// mesure : `N/A`, ce qui ne se lit pas, et un zéro — ffmpeg écrit
/// `fps=0.00` tant qu'il n'a rien mesuré. Le zéro est une règle de
/// `-progress`, pas de la lecture décimale, qui l'accepte.
fn measured(text: &str) -> Option<Ratio> {
    Ratio::from_decimal(text)
        .ok()
        .filter(|ratio| ratio.num() != 0)
}

/// `us` microsecondes, en secondes.
fn micros(us: i64) -> Timecode {
    match Timecode::new(us, MICROS_PER_SECOND) {
        Ok(seconds) => seconds,
        // `new` ne refuse qu'un dénominateur nul, et celui-ci est un million.
        Err(_) => unreachable!("un million n'est pas zéro"),
    }
}

/// `out_time / expected` en pour cent, entier par défaut, borné à
/// `[0, 100]` : un instant négatif — l'amorce d'un flux audio — vaut 0, et
/// ffmpeg peut finir un peu au-delà de la durée de la timeline, d'une
/// trame d'audio. `None` si `expected` n'est pas strictement positif : il
/// n'y a rien à atteindre.
fn percent(out_time: Timecode, expected: Timecode) -> Option<Percent> {
    if expected.num() <= 0 {
        return None;
    }
    let done = i128::from(out_time.num()) * 100 * i128::from(expected.den().get());
    let total = i128::from(out_time.den().get()) * i128::from(expected.num());
    let value = u8::try_from((done / total).clamp(0, 100)).ok()?;
    // Borné à 100 : `Percent::new` ne refuse pas.
    Percent::new(value).ok()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le bloc que `lines` décrivent, clos par `progress=continue`.
    fn block(lines: &[&str]) -> Block {
        let mut block = Block::default();
        for line in lines {
            assert_eq!(block.read(line.as_bytes()), None, "« {line} »");
        }
        block
    }

    #[test]
    fn a_progress_line_closes_the_block_and_names_the_last_one() {
        let mut block = Block::default();
        assert_eq!(block.read(b"progress=continue"), Some(false));
        assert_eq!(block.read(b"progress=end"), Some(true));
        assert_eq!(
            block.read(b"progress=whatever"),
            Some(false),
            "toute ligne `progress=` clôt le bloc ; seule `end` finit"
        );
    }

    #[test]
    fn every_measured_field_is_read_exactly() -> TestResult {
        let block = block(&[
            "frame=39",
            "fps=36.76",
            "stream_0_0_q=-0.0",
            "bitrate=N/A",
            "out_time_us=1718277",
            "out_time_ms=1718277",
            "out_time=00:00:01.718277",
            "speed=1.62x",
        ]);
        assert_eq!(
            block.finish(None),
            Progress {
                frame: 39,
                fps: Some(Ratio::new(919, 25)?),
                out_time: Timecode::new(1_718_277, 1_000_000)?,
                percent: None,
                speed: Some(Ratio::new(81, 50)?),
            }
        );
        Ok(())
    }

    #[test]
    fn before_the_first_measure_the_rates_are_absent_and_the_time_is_zero() -> TestResult {
        let block = block(&[
            "frame=0",
            "fps=0.00",
            "out_time_us=N/A",
            "out_time_ms=N/A",
            "out_time=N/A",
            "speed=N/A",
        ]);
        assert_eq!(
            block.finish(Some(Timecode::new(2, 1)?)),
            Progress {
                frame: 0,
                fps: None,
                out_time: Timecode::new(0, 1)?,
                percent: Some(Percent::new(0)?),
                speed: None,
            }
        );
        Ok(())
    }

    #[test]
    fn a_zero_is_no_measure() -> TestResult {
        assert_eq!(
            measured("0.00"),
            None,
            "la cadence avant la première mesure"
        );
        assert_eq!(measured("0"), None, "la vitesse à l'instant zéro");
        assert_eq!(measured("N/A"), None);
        assert_eq!(measured("0.998"), Some(Ratio::new(499, 500)?));
        Ok(())
    }

    #[test]
    fn without_a_video_stream_there_is_no_frame_and_no_rate() -> TestResult {
        let block = block(&["bitrate=N/A", "out_time_us=1000000", "speed= 332x"]);
        let progress = block.finish(None);
        assert_eq!((progress.frame, progress.fps), (0, None));
        assert_eq!(progress.speed, Some(Ratio::new(332, 1)?));
        Ok(())
    }

    #[test]
    fn out_time_ms_is_microseconds_and_only_stands_in_for_out_time_us() -> TestResult {
        let old_ffmpeg = block(&["out_time_ms=1500000"]);
        assert_eq!(old_ffmpeg.finish(None).out_time, Timecode::new(3, 2)?);
        let both = block(&["out_time_us=1500000", "out_time_ms=999"]);
        assert_eq!(
            both.finish(None).out_time,
            Timecode::new(3, 2)?,
            "`out_time_us` prime, quel que soit l'ordre"
        );
        let reversed = block(&["out_time_ms=999", "out_time_us=1500000"]);
        assert_eq!(reversed.finish(None).out_time, Timecode::new(3, 2)?);
        Ok(())
    }

    #[test]
    fn blanks_around_the_value_and_a_carriage_return_are_dropped() -> TestResult {
        let block = block(&["speed= 3.5x\r", "frame =7\r", "out_time_us= -23220 "]);
        let progress = block.finish(None);
        assert_eq!(progress.speed, Some(Ratio::new(7, 2)?));
        assert_eq!(progress.frame, 7);
        assert_eq!(progress.out_time, Timecode::new(-23_220, 1_000_000)?);
        Ok(())
    }

    #[test]
    fn a_line_that_is_not_utf8_or_has_no_equals_sign_is_ignored() {
        let mut block = Block::default();
        assert_eq!(block.read(b"frame=\xff"), None);
        assert_eq!(block.read(b"\xff\xfe=3"), None);
        assert_eq!(block.read(b"Press [q] to stop"), None);
        assert_eq!(block.read(b""), None);
        let progress = block.finish(None);
        assert_eq!(progress.frame, 0, "une valeur illisible vaut absente");
    }

    #[test]
    fn percent_is_the_floor_of_the_share_reached_bounded_to_the_scale() -> TestResult {
        let two_seconds = Timecode::new(2, 1)?;
        let at = |us: i64| percent(micros(us), two_seconds).map(Percent::value);
        assert_eq!(at(928_798), Some(46), "46,44 % : entier par défaut");
        assert_eq!(at(1_999_999), Some(99), "99,99 % n'est pas fini");
        assert_eq!(at(2_000_000), Some(100));
        assert_eq!(at(2_040_000), Some(100), "au-delà de la durée : borné");
        assert_eq!(at(-23_220), Some(0), "l'amorce audio, avant zéro");
        assert_eq!(
            percent(micros(1_000_000), Timecode::new(0, 1)?),
            None,
            "rien à atteindre"
        );
        assert_eq!(percent(micros(1_000_000), Timecode::new(-1, 1)?), None);
        Ok(())
    }
}
