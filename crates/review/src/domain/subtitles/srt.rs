//! Le texte `SubRip` d'une langue, lu par la fenêtre (SV-354) : chaque
//! réplique, son intervalle, son texte, et la place qu'occupent dans le
//! texte ses deux horodatages et ses lignes ; puis la réécriture d'un seul
//! de ces champs, le reste recopié octet pour octet.
//!
//! **La grammaire est celle du lecteur de la parole**
//! (`crates/speech/src/subtitles/srt/read.rs`), par lequel le serveur juge
//! tout texte qu'il attache : une marque d'ordre d'octets en tête, des fins
//! de ligne Windows, des lignes vides en nombre quelconque entre deux
//! répliques, les heures sur un chiffre ou plus ; un numéro lu, pas
//! vérifié ; une fin qui suit le début. Ce que le serveur a attaché, la
//! fenêtre le lit ; ce qu'il refuserait, elle ne le lit pas non plus.
//!
//! **Pourquoi un second lecteur.** Celui de la parole rend des segments, un
//! intervalle et un texte, sans la place qu'ils occupaient dans le fichier :
//! une correction réécrite depuis eux toucherait chaque réplique, la marque
//! d'ordre d'octets, les fins de ligne et les numéros changeant
//! (`Transcript::to_srt`), ce que `subtitles_get` rendrait ensuite. Retrouver
//! ces places à côté de lui demanderait un second parcours des mêmes lignes,
//! qui devrait s'accorder avec le sien sur chaque réplique : une seule
//! lecture, ici, en est la seule règle. Et aucun crate n'entre dans l'arbre
//! de la fenêtre.
//!
//! **Une ligne est celle de `str::lines`** : coupée sur `\n`, sans le `\r`
//! qui le précède ; un `\r` isolé reste dans la ligne.

use std::ops::Range;

use svarog_timeline::{TimeRange, Timecode};

/// La marque d'ordre d'octets qu'un éditeur pose en tête.
const BOM: char = '\u{feff}';

/// Ce qui sépare les deux horodatages d'une réplique.
const ARROW: &str = " --> ";

/// Une réplique d'un texte `SubRip`, et où ses champs y sont écrits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    /// Son numéro, tel qu'il est écrit, blancs de bord ôtés.
    pub number: String,
    /// `[début, fin)`, à la milliseconde.
    pub span: TimeRange,
    /// Ses lignes, jointes par `\n`.
    pub text: String,
    /// Les octets de l'horodatage du début.
    pub(in crate::domain) start_at: Range<usize>,
    /// Ceux de l'horodatage de la fin.
    pub(in crate::domain) end_at: Range<usize>,
    /// Ceux de ses lignes, de la première à la fin de la dernière, sans la
    /// fin de ligne qui la suit.
    pub(in crate::domain) lines_at: Range<usize>,
    /// La fin de ligne de son horodatage, que ses lignes réécrites
    /// reprennent.
    pub(in crate::domain) eol: &'static str,
}

/// Ce qu'une correction change d'une réplique : un champ à la fois.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::domain) enum Change {
    /// Son texte, ses lignes séparées par `\n`.
    Text(String),
    /// Son début.
    Start(Timecode),
    /// Sa fin.
    End(Timecode),
}

/// Un texte qui n'est pas du `SubRip` que le serveur aurait attaché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("sous-titres illisibles")]
pub struct Illegible;

/// Une ligne de texte, sans sa fin : où elle commence, et la fin qui la
/// suit, vide sur la dernière ligne d'un texte qui n'en a pas.
struct Line<'a> {
    text: &'a str,
    at: usize,
    eol: &'static str,
}

/// Chaque réplique de `srt`, dans l'ordre du texte.
pub(super) fn cues(srt: &str) -> Result<Vec<Cue>, Illegible> {
    let from = if srt.starts_with(BOM) {
        BOM.len_utf8()
    } else {
        0
    };
    let mut lines = lines(srt, from);
    let mut cues = Vec::new();
    while let Some(cue) = cue(&mut lines)? {
        cues.push(cue);
    }
    Ok(cues)
}

/// Les lignes de `srt` à partir de l'octet `from`.
fn lines(srt: &str, from: usize) -> impl Iterator<Item = Line<'_>> {
    let mut at = from;
    let rest = srt.get(from..).unwrap_or_default();
    rest.split_inclusive('\n').map(move |piece| {
        let start = at;
        at += piece.len();
        let (text, eol) = match piece.strip_suffix('\n') {
            Some(line) => line
                .strip_suffix('\r')
                .map_or((line, "\n"), |line| (line, "\r\n")),
            None => (piece, ""),
        };
        Line {
            text,
            at: start,
            eol,
        }
    })
}

/// La réplique suivante, ou `None` quand il ne reste que des lignes vides.
fn cue<'a>(lines: &mut impl Iterator<Item = Line<'a>>) -> Result<Option<Cue>, Illegible> {
    let Some(number) = lines.find(|line| !line.text.trim().is_empty()) else {
        return Ok(None);
    };
    let number = number.text.trim();
    if !is_number(number) {
        return Err(Illegible);
    }
    let timing = lines.next().ok_or(Illegible)?;
    let (start_at, end_at, span) = timing_of(&timing)?;
    let body: Vec<Line<'a>> = lines
        .take_while(|line| !line.text.trim().is_empty())
        .collect();
    let (Some(first), Some(last)) = (body.first(), body.last()) else {
        return Err(Illegible);
    };
    let text: Vec<&str> = body.iter().map(|line| line.text).collect();
    Ok(Some(Cue {
        number: number.to_owned(),
        span,
        text: text.join("\n"),
        start_at,
        end_at,
        lines_at: first.at..last.at + last.text.len(),
        eol: timing.eol,
    }))
}

/// Les octets des deux horodatages de la ligne `timing`, et l'intervalle
/// qu'ils disent.
fn timing_of(timing: &Line<'_>) -> Result<(Range<usize>, Range<usize>, TimeRange), Illegible> {
    let trimmed = timing.text.trim();
    let from = timing.at + (timing.text.len() - timing.text.trim_start().len());
    let (left, right) = trimmed.split_once(ARROW).ok_or(Illegible)?;
    let (start_at, start) = stamp(left, from)?;
    let (end_at, end) = stamp(right, from + left.len() + ARROW.len())?;
    let duration = end.checked_sub(start).map_err(|_| Illegible)?;
    let span = TimeRange::new(start, duration).map_err(|_| Illegible)?;
    Ok((start_at, end_at, span))
}

/// L'horodatage que `text`, écrit à l'octet `at`, porte entre ses blancs :
/// ses octets, et l'instant qu'il dit.
fn stamp(text: &str, at: usize) -> Result<(Range<usize>, Timecode), Illegible> {
    let from = at + (text.len() - text.trim_start().len());
    let written = text.trim();
    let instant = instant(written).ok_or(Illegible)?;
    Ok((from..from + written.len(), instant))
}

/// `HH:MM:SS,mmm` : les heures sur un chiffre au moins et neuf au plus,
/// minutes et secondes sur deux et sous 60, millisecondes sur trois.
fn instant(text: &str) -> Option<Timecode> {
    let (hours, rest) = text.split_once(':')?;
    let (minutes, rest) = rest.split_once(':')?;
    let (seconds, millis) = rest.split_once(',')?;
    let total = digits(hours, 1, 9)? * 3_600_000
        + digits(minutes, 2, 2).filter(|&minutes| minutes < 60)? * 60_000
        + digits(seconds, 2, 2).filter(|&seconds| seconds < 60)? * 1_000
        + digits(millis, 3, 3)?;
    Timecode::new(total, 1_000).ok()
}

/// La valeur de `text` s'il est fait de `min` à `max` chiffres ASCII.
fn digits(text: &str, min: usize, max: usize) -> Option<i64> {
    let wide = (min..=max).contains(&text.len());
    (wide && is_number(text)).then(|| text.parse().ok())?
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `srt` où `change` remplace, dans la réplique `cue`, le champ qu'il
/// nomme, et lui seul ; `None` pour un instant que `SubRip` n'écrit pas.
pub(in crate::domain) fn rewritten(srt: &str, cue: &Cue, change: &Change) -> Option<String> {
    let (bytes, written) = match change {
        Change::Text(text) => (&cue.lines_at, text.replace('\n', cue.eol)),
        Change::Start(at) => (&cue.start_at, written(*at)?),
        Change::End(at) => (&cue.end_at, written(*at)?),
    };
    let mut rewritten = String::with_capacity(srt.len() + written.len());
    rewritten.push_str(srt.get(..bytes.start)?);
    rewritten.push_str(&written);
    rewritten.push_str(srt.get(bytes.end..)?);
    Some(rewritten)
}

/// `at` en `HH:MM:SS,mmm`, les heures sur deux chiffres au moins ; `None`
/// s'il est négatif ou tombe entre deux millisecondes.
fn written(at: Timecode) -> Option<String> {
    let thousandths = i128::from(at.num()) * 1_000;
    let den = i128::from(at.den().get());
    if at.num() < 0 || thousandths % den != 0 {
        return None;
    }
    let millis = thousandths / den;
    let (hours, rest) = (millis / 3_600_000, millis % 3_600_000);
    let (minutes, rest) = (rest / 60_000, rest % 60_000);
    let (seconds, millis) = (rest / 1_000, rest % 1_000);
    Some(format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}"))
}
