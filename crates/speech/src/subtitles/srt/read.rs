//! Relecture d'un fichier `SubRip` : ce que `to_srt` écrit, avec les
//! libertés d'un éditeur ; le reste est refusé, ligne à la main.

use std::iter::Enumerate;
use std::str::Lines;

use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::confidence::Confidence;
use crate::error::Error;
use crate::segment::Segment;

const TIMING_EXPECTED: &str = "horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` attendu";

/// Un segment par sous-titre de `srt`, dans l'ordre du fichier.
pub(super) fn segments(srt: &str) -> Result<Vec<Segment>, Error> {
    let mut lines = srt
        .strip_prefix('\u{feff}')
        .unwrap_or(srt)
        .lines()
        .enumerate();
    let mut segments = Vec::new();
    while let Some(segment) = read_cue(&mut lines)? {
        segments.push(segment);
    }
    Ok(segments)
}

fn syntax(line: usize, reason: &str) -> Error {
    Error::SubtitleSyntax {
        line,
        reason: reason.to_owned(),
    }
}

/// Le prochain sous-titre, ou `None` quand il ne reste que des lignes vides.
fn read_cue(lines: &mut Enumerate<Lines<'_>>) -> Result<Option<Segment>, Error> {
    let Some((index, number)) = lines.find(|(_, line)| !line.trim().is_empty()) else {
        return Ok(None);
    };
    if !is_number(number.trim()) {
        return Err(syntax(index + 1, "numéro de sous-titre attendu"));
    }
    let (index, timing) = lines
        .next()
        .ok_or_else(|| syntax(index + 2, TIMING_EXPECTED))?;
    let range = parse_timing(timing.trim()).map_err(|reason| syntax(index + 1, reason))?;
    let text: Vec<&str> = lines
        .by_ref()
        .map(|(_, line)| line)
        .take_while(|line| !line.trim().is_empty())
        .collect();
    if text.is_empty() {
        return Err(syntax(index + 2, "texte attendu"));
    }
    Ok(Some(Segment::new(
        range,
        text.join("\n"),
        vec![],
        certain(),
    )?))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn parse_timing(line: &str) -> Result<TimeRange, &'static str> {
    let (start, end) = line.split_once(" --> ").ok_or(TIMING_EXPECTED)?;
    let start = parse_timestamp(start.trim()).ok_or(TIMING_EXPECTED)?;
    let end = parse_timestamp(end.trim()).ok_or(TIMING_EXPECTED)?;
    // Les heures tiennent dans un `u32` : ni la différence ni la somme de
    // `TimeRange::new` ne débordent, seule une fin qui ne suit pas le début
    // est refusée.
    end.checked_sub(start)
        .ok()
        .and_then(|duration| TimeRange::new(start, duration).ok())
        .ok_or("la fin ne suit pas le début")
}

/// `HH:MM:SS,mmm` : les heures sur un chiffre au moins, minutes et
/// secondes sur deux et sous 60, millisecondes sur trois.
fn parse_timestamp(text: &str) -> Option<Timecode> {
    let (hours, rest) = text.split_once(':')?;
    let (minutes, rest) = rest.split_once(':')?;
    let (seconds, millis) = rest.split_once(',')?;
    let hours = digits(hours, 1, 9)?;
    let minutes = digits(minutes, 2, 2).filter(|&minutes| minutes < 60)?;
    let seconds = digits(seconds, 2, 2).filter(|&seconds| seconds < 60)?;
    let millis = digits(millis, 3, 3)?;
    let total = i64::from(hours) * 3_600_000
        + i64::from(minutes) * 60_000
        + i64::from(seconds) * 1_000
        + i64::from(millis);
    let Ok(at) = Timecode::new(total, 1_000) else {
        // `Timecode::new` ne refuse qu'un dénominateur nul.
        unreachable!("la base des millisecondes n'est pas nulle")
    };
    Some(at)
}

/// La valeur de `text` s'il est fait de `min` à `max` chiffres.
fn digits(text: &str, min: usize, max: usize) -> Option<u32> {
    ((min..=max).contains(&text.len()) && is_number(text))
        .then(|| text.parse().ok())
        .flatten()
}

/// La confiance d'un texte relu par un humain : `1`.
fn certain() -> Confidence {
    match Ratio::new(1, 1).map(Confidence::new) {
        Ok(Ok(certain)) => certain,
        // `1/1` : dénominateur non nul, pas plus que 1.
        _ => unreachable!("1/1 est une probabilité"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le message de refus de `srt`, ou « accepté ».
    fn refused(srt: &str) -> String {
        match segments(srt) {
            Ok(_) => "accepté".to_owned(),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn segments_name_the_line_where_the_structure_breaks() {
        assert_eq!(
            refused("\n\nun\n00:00:00,000 --> 00:00:01,000\nBonjour\n"),
            "sous-titres, ligne 3 : numéro de sous-titre attendu"
        );
        assert_eq!(
            refused("1\n"),
            "sous-titres, ligne 2 : horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` attendu"
        );
        assert_eq!(
            refused("1\n00:00:00,000 --> 00:00:01,000\n\n2\n"),
            "sous-titres, ligne 3 : texte attendu"
        );
    }

    #[test]
    fn segments_name_the_line_of_a_bad_timing() {
        assert_eq!(
            refused("1\n00:00:00.000 --> 00:00:01.000\nBonjour\n"),
            "sous-titres, ligne 2 : horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` attendu",
            "la virgule est celle de SubRip"
        );
        assert_eq!(
            refused("1\n00:00:01,000 --> 00:00:01,000\nBonjour\n"),
            "sous-titres, ligne 2 : la fin ne suit pas le début"
        );
        assert_eq!(
            refused(concat!(
                "1\n00:00:00,000 --> 00:00:01,000\nBonjour\n\n",
                "2\n00:00:02,000 --> 00:60:00,000\nSuite\n"
            )),
            "sous-titres, ligne 6 : horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` attendu",
            "soixante minutes n'existent pas"
        );
    }

    #[test]
    fn segments_accept_an_empty_file_and_any_number_of_blank_lines() {
        assert_eq!(refused(""), "accepté");
        assert_eq!(refused("\n\n\n"), "accepté");
        assert_eq!(
            refused("\n\n1\n00:00:00,000 --> 00:00:01,000\nBonjour\n\n\n\n"),
            "accepté"
        );
    }

    #[test]
    fn parse_timestamp_refuses_signs_and_short_or_long_fields() {
        for text in [
            "+0:00:00,000",
            "00:0:00,000",
            "00:00:00,5",
            "00:00:00,0000",
            ":00:00,000",
            "00:00:00",
        ] {
            assert!(parse_timestamp(text).is_none(), "{text}");
        }
    }
}
