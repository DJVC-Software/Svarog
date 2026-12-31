//! La lecture d'un fichier SRT : des blocs `numéro / horodatage / texte`
//! séparés par une ligne vide.
//!
//! ```text
//! 1
//! 00:00:01,000 --> 00:00:02,500
//! Здраво, свете
//! ```
//!
//! Le format n'a pas de norme ; ce qui est lu ici est ce que produisent
//! les outils de transcription du jalon M4 et ce que ffmpeg écrit : un
//! numéro, un horodatage (`timing.rs`), le texte sur une ou plusieurs
//! lignes. Le numéro est lu pour être jugé, jamais gardé : l'ordre
//! d'affichage est celui du fichier, et une numérotation qui saute ne
//! change rien.
//!
//! Ce que le fichier a de mal formé est refusé avec sa ligne
//! ([`Error::Srt`]) plutôt que sauté en silence : un sous-titre manquant
//! au rendu se voit trop tard.

use std::fmt::{self, Display, Formatter};

use svarog_timeline::TimeRange;

use super::error::Error;

mod timing;

/// Un sous-titre : l'intervalle où il s'affiche, et son texte.
///
/// Les lignes d'un bloc sont jointes par `\n` ; c'est l'écriture du
/// script ASS (`ass.rs`) qui les traduit dans sa propre convention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cue {
    /// Quand le sous-titre s'affiche.
    pub range: TimeRange,
    /// Ce qu'il dit.
    pub text: String,
}

/// Ce qu'un fichier SRT peut avoir de mal formé.
///
/// Porté par [`Error::Srt`] avec le numéro de ligne, pour que la
/// correction se fasse dans le fichier plutôt qu'à l'aveugle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrtDefect {
    /// Un bloc commence par son numéro ; celui-ci n'en est pas un.
    Number,
    /// L'horodatage `HH:MM:SS,mmm --> HH:MM:SS,mmm` manque ou ne se lit
    /// pas.
    Timing,
    /// Les deux instants ne forment pas un intervalle : la fin n'est pas
    /// après le début.
    Range,
    /// Un bloc sans texte n'affiche rien.
    Text,
}

impl Display for SrtDefect {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Number => "numéro de bloc attendu",
            Self::Timing => "horodatage HH:MM:SS,mmm --> HH:MM:SS,mmm attendu",
            Self::Range => "intervalle vide : la fin n'est pas après le début",
            Self::Text => "texte attendu",
        })
    }
}

/// Les lignes du fichier, numérotées à partir de zéro.
type Lines<'a> = std::iter::Enumerate<std::str::Lines<'a>>;

/// Les sous-titres de `srt`, dans l'ordre du fichier.
///
/// # Errors
///
/// [`Error::Srt`] à la première ligne qui ne se lit pas, avec ce qu'elle
/// a de mal formé.
pub(super) fn cues(srt: &str) -> Result<Vec<Cue>, Error> {
    // Le BOM d'un fichier écrit sous Windows précède le numéro du premier
    // bloc ; laissé là, il le rendrait illisible.
    let mut lines = srt.trim_start_matches('\u{feff}').lines().enumerate();
    let mut cues = Vec::new();
    while let Some((at, line)) = lines.next() {
        if line.trim().is_empty() {
            continue;
        }
        cues.push(cue(at, line, &mut lines)?);
    }
    Ok(cues)
}

/// Les sous-titres de `srt` tels que le conseil avant publication les lit
/// (SV-439) : où chacun s'affiche, et ce qu'il dit.
///
/// # Errors
///
/// [`Error::Srt`] à la première ligne qui ne se lit pas.
pub fn srt_cues(srt: &str) -> Result<Vec<svarog_timeline::Cue>, Error> {
    Ok(cues(srt)?
        .into_iter()
        .map(|cue| svarog_timeline::Cue {
            span: cue.range,
            text: cue.text,
        })
        .collect())
}

/// Le refus de la ligne `at`, comptée à partir de zéro.
pub(super) fn defect(at: usize, defect: SrtDefect) -> Error {
    Error::Srt {
        line: at + 1,
        defect,
    }
}

/// Le bloc dont `number` est la ligne de numéro, à la ligne `at`.
fn cue(at: usize, number: &str, lines: &mut Lines<'_>) -> Result<Cue, Error> {
    // Le numéro n'est pas gardé (voir l'en-tête), mais il est jugé : ce
    // qui n'est pas un bloc SRT doit être refusé, pas lu de travers.
    let number = number.trim();
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(defect(at, SrtDefect::Number));
    }
    let Some((at, timing)) = lines.next() else {
        return Err(defect(at + 1, SrtDefect::Timing));
    };
    let range = timing::interval(at, timing)?;
    let text = text(lines);
    if text.is_empty() {
        return Err(defect(at + 1, SrtDefect::Text));
    }
    Ok(Cue { range, text })
}

/// Les lignes jusqu'à la ligne vide ou la fin du fichier, jointes par un
/// saut de ligne.
fn text(lines: &mut Lines<'_>) -> String {
    let mut text = String::new();
    for (_, line) in lines {
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un SRT de deux blocs, cyrillique, le second sur deux lignes.
    const TWO_CUES: &str = "1\n00:00:01,000 --> 00:00:02,500\nЗдраво, свете\n\n\
                            2\n00:01:00,250 --> 01:00:00,000\nПрви ред\nДруги ред\n";

    /// Le refus, ou les intervalles et textes lus.
    fn read(srt: &str) -> String {
        match cues(srt) {
            Err(error) => error.to_string(),
            Ok(cues) => cues
                .iter()
                .map(|cue| format!("{:?} {}", cue.range, cue.text.replace('\n', "|")))
                .collect::<Vec<_>>()
                .join(" / "),
        }
    }

    #[test]
    fn each_block_gives_its_interval_and_its_text() {
        assert_eq!(
            read(TWO_CUES),
            "[1/1, 5/2) Здраво, свете / [241/4, 3600/1) Први ред|Други ред"
        );
    }

    #[test]
    fn a_bom_blank_lines_and_crlf_do_not_change_what_is_read() {
        let windows = format!("\u{feff}{}", TWO_CUES.replace('\n', "\r\n"));
        assert_eq!(read(&windows), read(TWO_CUES));
        let spaced = format!("\n\n{}\n\n\n", TWO_CUES.replace("\n\n", "\n\n\n"));
        assert_eq!(read(&spaced), read(TWO_CUES));
    }

    #[test]
    fn a_block_that_does_not_start_with_a_number_is_refused_at_its_line() {
        assert_eq!(
            read("1\n00:00:01,000 --> 00:00:02,000\nx\n\nun\n"),
            "sous-titres : ligne 5 : numéro de bloc attendu"
        );
        assert_eq!(
            read("+1\n00:00:01,000 --> 00:00:02,000\nx\n"),
            "sous-titres : ligne 1 : numéro de bloc attendu"
        );
    }

    /// Ce que l'horodatage lui-même peut avoir de mal formé est jugé par
    /// `timing.rs` ; ici, sa place dans le bloc.
    #[test]
    fn the_timing_is_read_on_the_line_after_the_number() {
        assert_eq!(
            read("1\n00:00:01,000 --> 00:00:02,000\nx\n\n2\nmidi\ny\n"),
            "sous-titres : ligne 6 : horodatage HH:MM:SS,mmm --> HH:MM:SS,mmm attendu"
        );
        assert_eq!(
            read("1\n"),
            "sous-titres : ligne 2 : horodatage HH:MM:SS,mmm --> HH:MM:SS,mmm attendu",
            "un bloc coupé après son numéro"
        );
    }

    #[test]
    fn a_block_without_text_is_refused_at_the_line_where_it_should_be() {
        assert_eq!(
            read("1\n00:00:01,000 --> 00:00:02,000\n\n2\n"),
            "sous-titres : ligne 3 : texte attendu"
        );
        assert_eq!(
            read("1\n00:00:01,000 --> 00:00:02,000\n"),
            "sous-titres : ligne 3 : texte attendu",
            "un bloc coupé après son horodatage"
        );
    }

    #[test]
    fn an_empty_file_has_no_subtitle() {
        assert_eq!(read(""), "");
        assert_eq!(read("\n\n  \n"), "");
    }
}
