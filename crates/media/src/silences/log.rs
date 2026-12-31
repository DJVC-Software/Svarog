//! Ce que `silencedetect` écrit dans le journal de ffmpeg, et les
//! intervalles qu'on en tire.
//!
//! Le filtre écrit une ligne quand le son passe sous le seuil, une autre
//! quand il en ressort, au niveau `info`, entre toutes celles que ffmpeg
//! y écrit lui-même :
//!
//! ```text
//! [Parsed_silencedetect_0 @ 0x55d1c0] silence_start: 2.999979
//! [Parsed_silencedetect_0 @ 0x55d1c0] silence_end: 4.000042 | silence_duration: 1.000063
//! ```
//!
//! Le nom entre crochets dépend de la version : ffmpeg 9 écrit celui de
//! l'instance, `Parsed_silencedetect_0`, ffmpeg 8.0.1 celui de la classe,
//! `[silencedetect @ 0x7fb318]` — mesuré, même commande, même fichier. Les
//! deux se lisent : la CI tourne sur l'un, les postes sur l'autre.
//!
//! Seules les lignes du filtre sont lues : ffmpeg écrit aussi le chemin
//! du média dans le journal, et un nom de fichier peut contenir n'importe
//! quoi. Les instants sont en secondes décimales, tels que `av_ts2timestr`
//! les écrit ; ils se lisent chiffre à chiffre, jamais par un `f64`
//! ([`Timecode::from_decimal`]). La durée n'est pas gardée : c'est la
//! différence des deux bornes, et ffmpeg l'arrondit à part.
//!
//! Un flux horodaté avant zéro — certains conteneurs y commencent —
//! donne un instant négatif ; la timeline lit le média depuis son premier
//! instant, ce qui précède est ramené à zéro. Un silence encore ouvert à
//! la fin du journal — ffmpeg le ferme lui-même à la fin du flux, mais
//! rien ne l'y oblige — se ferme à la durée sondée du média. Ce qui n'a
//! plus d'étendue une fois borné n'est pas rendu.

use svarog_timeline::{TimeRange, Timecode};

/// Le nom de l'instance, suivi de son rang dans le graphe (ffmpeg 9).
const INSTANCE_PREFIX: &str = "Parsed_silencedetect_";

/// Le nom de la classe du filtre (ffmpeg 8).
const CLASS_NAME: &str = "silencedetect";

/// Ce qui précède l'instant où le son passe sous le seuil.
const START_KEY: &str = "silence_start:";

/// Ce qui précède l'instant où le son en ressort.
const END_KEY: &str = "silence_end:";

enum Event {
    Start(Timecode),
    End(Timecode),
}

/// Les silences `[début, fin)` dans l'ordre du média, adjacents ou
/// chevauchants fusionnés ; un silence ouvert quand le journal s'arrête
/// se ferme à `duration`.
///
/// `Err` porte la ligne en cause : un instant qui ne se lit pas, une fin
/// sans début, deux débuts de suite. Un journal qui n'a pas la forme
/// attendue n'est pas un média sans silence.
pub(super) fn silences(stderr: &[u8], duration: Timecode) -> Result<Vec<TimeRange>, String> {
    let mut bounds = Vec::new();
    let mut open = None;
    for line in String::from_utf8_lossy(stderr).lines() {
        match (event(line)?, open) {
            (None, _) => {}
            (Some(Event::Start(at)), None) => open = Some(at),
            (Some(Event::End(at)), Some(start)) => {
                open = None;
                bounds.push((start, at));
            }
            // Le filtre alterne toujours : ce journal n'est pas le sien.
            (Some(_), _) => return Err(line.to_owned()),
        }
    }
    if let Some(start) = open {
        bounds.push((start, duration));
    }
    merged(bounds)
}

/// Ce que dit une ligne du filtre ; `None` pour toute autre ligne.
fn event(line: &str) -> Result<Option<Event>, String> {
    if !is_filter_line(line) {
        return Ok(None);
    }
    let parsed = if let Some((_, rest)) = line.split_once(START_KEY) {
        instant(rest).map(Event::Start)
    } else if let Some((_, rest)) = line.split_once(END_KEY) {
        instant(rest).map(Event::End)
    } else {
        return Ok(None);
    };
    parsed.map(Some).ok_or_else(|| line.to_owned())
}

/// `[<nom> @ <adresse>] …` où le nom est celui du filtre, sous l'une ou
/// l'autre forme.
fn is_filter_line(line: &str) -> bool {
    line.strip_prefix('[')
        .and_then(|rest| rest.split_once(" @ "))
        .is_some_and(|(name, _)| name == CLASS_NAME || name.starts_with(INSTANCE_PREFIX))
}

/// Le premier mot après la clé — la fin est suivie de `| silence_duration:
/// …` — lu exactement ; un instant négatif vaut zéro.
fn instant(rest: &str) -> Option<Timecode> {
    let text = rest.split_whitespace().next()?;
    match text.strip_prefix('-') {
        Some(negative) => Timecode::from_decimal(negative)
            .and_then(|_| Timecode::new(0, 1))
            .ok(),
        None => Timecode::from_decimal(text).ok(),
    }
}

/// Les bornes triées par début, celles qui se touchent ou se recouvrent
/// réunies, celles sans étendue écartées.
fn merged(mut bounds: Vec<(Timecode, Timecode)>) -> Result<Vec<TimeRange>, String> {
    bounds.sort_unstable();
    let mut joined: Vec<(Timecode, Timecode)> = Vec::new();
    for (start, end) in bounds {
        if end <= start {
            continue;
        }
        match joined.last_mut() {
            Some((_, last_end)) if start <= *last_end => *last_end = (*last_end).max(end),
            _ => joined.push((start, end)),
        }
    }
    joined
        .into_iter()
        .map(|(start, end)| {
            end.checked_sub(start)
                .and_then(|length| TimeRange::new(start, length))
                .map_err(|error| format!("silence [{start:?}, {end:?}) : {error}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    const ONE_GAP: &str = "\
Input #0, wav, from 'silence_start: 3.wav':
  Duration: 00:00:07.00, bitrate: 768 kb/s
[Parsed_silencedetect_0 @ 0x2] silence_start: 2.999979
[Parsed_silencedetect_0 @ 0x2] silence_end: 4.000042 | silence_duration: 1.000063
size=N/A time=00:00:07.00 bitrate=N/A speed=1.28e+03x elapsed=0:00:00.00
";

    fn at(num: i64, den: u32) -> Result<Timecode, svarog_timeline::Error> {
        Timecode::new(num, den)
    }

    fn range(start: (i64, u32), end: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
        let (start, end) = (at(start.0, start.1)?, at(end.0, end.1)?);
        Ok(TimeRange::new(start, end.checked_sub(start)?)?)
    }

    #[test]
    fn a_start_and_an_end_give_their_exact_bounds_and_the_path_is_not_read() -> TestResult {
        assert_eq!(
            silences(ONE_GAP.as_bytes(), at(7, 1)?),
            Ok(vec![range((2_999_979, 1_000_000), (4_000_042, 1_000_000))?])
        );
        Ok(())
    }

    #[test]
    fn the_lines_ffmpeg_8_writes_under_the_class_name_are_read_too() -> TestResult {
        // Copié de ffmpeg 8.0.1 sur la fixture de `tests/silences.rs`.
        let log = "\
[silencedetect @ 0x7fb318003ac0] silence_start: 2.999979
[silencedetect @ 0x7fb318003ac0] silence_end: 4.000042 | silence_duration: 1.000063
";
        assert_eq!(
            silences(log.as_bytes(), at(7, 1)?),
            Ok(vec![range((2_999_979, 1_000_000), (4_000_042, 1_000_000))?])
        );
        Ok(())
    }

    #[test]
    fn a_line_of_another_filter_or_of_ffmpeg_itself_is_not_read() -> TestResult {
        let log = "\
[silencedetector @ 0x2] silence_start: 1
[Parsed_volumedetect_0 @ 0x2] silence_start: 1
silencedetect @ 0x2] silence_start: 1
[out#0/null @ 0x2] silence_start: 1
";
        assert_eq!(silences(log.as_bytes(), at(7, 1)?), Ok(vec![]));
        Ok(())
    }

    #[test]
    fn a_log_without_any_filter_line_is_no_silence_at_all() -> TestResult {
        assert_eq!(silences(b"", at(7, 1)?), Ok(vec![]));
        let other_key = "[Parsed_silencedetect_0 @ 0x2] channel: 0\n";
        assert_eq!(silences(other_key.as_bytes(), at(7, 1)?), Ok(vec![]));
        Ok(())
    }

    #[test]
    fn a_silence_still_open_at_the_end_closes_at_the_duration() -> TestResult {
        let log = b"[Parsed_silencedetect_0 @ 0x2] silence_start: 3\n";
        assert_eq!(silences(log, at(5, 1)?), Ok(vec![range((3, 1), (5, 1))?]));
        // Ouvert à la durée, ou après elle : rien à rendre.
        assert_eq!(silences(log, at(3, 1)?), Ok(vec![]));
        assert_eq!(silences(log, at(2, 1)?), Ok(vec![]));
        Ok(())
    }

    #[test]
    fn a_negative_instant_is_brought_back_to_zero() -> TestResult {
        let log = "\
[Parsed_silencedetect_0 @ 0x2] silence_start: -0.5
[Parsed_silencedetect_0 @ 0x2] silence_end: 0.5 | silence_duration: 1
[Parsed_silencedetect_0 @ 0x2] silence_start: -3
[Parsed_silencedetect_0 @ 0x2] silence_end: -2 | silence_duration: 1
";
        assert_eq!(
            silences(log.as_bytes(), at(7, 1)?),
            Ok(vec![range((0, 1), (1, 2))?])
        );
        Ok(())
    }

    #[test]
    fn touching_or_overlapping_silences_are_merged_in_order() -> TestResult {
        let log = "\
[Parsed_silencedetect_0 @ 0x2] silence_start: 6
[Parsed_silencedetect_0 @ 0x2] silence_end: 6.5 | silence_duration: 0.5
[Parsed_silencedetect_0 @ 0x2] silence_start: 1
[Parsed_silencedetect_0 @ 0x2] silence_end: 2 | silence_duration: 1
[Parsed_silencedetect_0 @ 0x2] silence_start: 2
[Parsed_silencedetect_0 @ 0x2] silence_end: 2.25 | silence_duration: 0.25
[Parsed_silencedetect_0 @ 0x2] silence_start: 2.1
[Parsed_silencedetect_0 @ 0x2] silence_end: 3 | silence_duration: 0.9
[Parsed_silencedetect_0 @ 0x2] silence_start: 1.5
[Parsed_silencedetect_0 @ 0x2] silence_end: 1.75 | silence_duration: 0.25
";
        assert_eq!(
            silences(log.as_bytes(), at(7, 1)?),
            Ok(vec![range((1, 1), (3, 1))?, range((6, 1), (13, 2))?])
        );
        Ok(())
    }

    #[test]
    fn an_unreadable_instant_names_its_line() -> TestResult {
        let line = "[Parsed_silencedetect_0 @ 0x2] silence_start: NOPTS";
        assert_eq!(
            silences(format!("{line}\n").as_bytes(), at(7, 1)?),
            Err(line.to_owned())
        );
        Ok(())
    }

    #[test]
    fn an_end_without_a_start_or_two_starts_in_a_row_name_their_line() -> TestResult {
        let end = "[Parsed_silencedetect_0 @ 0x2] silence_end: 4 | silence_duration: 1";
        assert_eq!(
            silences(format!("{end}\n").as_bytes(), at(7, 1)?),
            Err(end.to_owned())
        );
        let start = "[Parsed_silencedetect_0 @ 0x2] silence_start: 3";
        assert_eq!(
            silences(format!("{start}\n{start}\n").as_bytes(), at(7, 1)?),
            Err(start.to_owned())
        );
        Ok(())
    }
}
