//! Les répliques hors karaoké (SV-479) : chacune à l'instant de son bloc,
//! ses lignes posées sur la marge du bas, centrées.
//!
//! **Svarog coupe lui-même une ligne trop large**, quand la police est
//! mesurée : la coupure équilibrée du karaoké (`karaoke/layout.rs`), dans
//! la largeur que libass laisse entre les marges des côtés. libass ne la
//! replie plus (`\q2`), si bien que la fenêtre et lui montrent la même
//! coupure. Une ligne qui tient reste telle que le bloc l'écrit, et sans
//! mesure, libass replie comme avant.
//!
//! **Les places sont celles de libass** : la dernière ligne posée sur la
//! marge du bas, les autres au-dessus d'une hauteur de ligne chacune.

use super::super::error::Error;
use super::super::face::FaceMetrics;
use super::super::srt::Cue;
use super::clock;
use super::height::Heights;
use super::karaoke::best;
use super::plan::{Beat, BeatLine};

/// Au-delà, une ligne se coupe sans chercher l'équilibre : le nombre de
/// coupures possibles croît trop vite.
const BALANCED_WORDS: usize = 16;

/// La place d'une réplique : l'image, le corps, la marge et la police.
#[derive(Debug, Clone, Copy)]
pub(super) struct Page<'a> {
    pub(super) frame: (u32, u32),
    pub(super) size: u32,
    pub(super) margin: u32,
    pub(super) face: &'a FaceMetrics,
    /// La marge du bas de chaque réplique (SV-486).
    pub(super) heights: &'a Heights,
}

/// Les instants de `cues`, une réplique chacun, posées dans `page`.
///
/// # Errors
///
/// [`Error::TimeOverflow`] si un instant ne s'écrit pas en centièmes.
pub(super) fn beats(cues: &[Cue], page: &Page<'_>) -> Result<Vec<Beat>, Error> {
    let mut beats = Vec::with_capacity(cues.len());
    for (rank, cue) in cues.iter().enumerate() {
        let mut texts = Vec::new();
        let mut broken = false;
        for line in cue.text.split('\n') {
            let parts = wrapped(line, page);
            broken |= parts.len() > 1;
            texts.extend(parts);
        }
        beats.push(Beat {
            start: clock::centis(cue.range.start())?,
            end: clock::centis(cue.range.end())?,
            cues: rank..rank + 1,
            lines: placed(texts, page, page.heights.of(rank).unwrap_or(page.margin)),
            spot: None,
            entrance: None,
            drawable: false,
            broken,
        });
    }
    Ok(beats)
}

/// `texts`, une ligne chacun, de haut en bas, la dernière sur la marge du
/// bas `margin`.
fn placed(texts: Vec<String>, page: &Page<'_>, margin: u32) -> Vec<BeatLine> {
    let (width, height) = page.frame;
    let step = page.face.ass_size(page.size);
    let bottom = height.saturating_sub(margin);
    let count = u32::try_from(texts.len()).unwrap_or(1);
    texts
        .into_iter()
        .enumerate()
        .map(|(rank, text)| {
            let above = count - 1 - u32::try_from(rank).unwrap_or(0);
            BeatLine {
                text,
                at: (width / 2, bottom.saturating_sub(above * step)),
                hidden: None,
            }
        })
        .collect()
}

/// `line` coupée pour tenir entre les marges des côtés ; telle quelle si
/// elle tient, ou si la police n'est pas mesurée.
fn wrapped(line: &str, page: &Page<'_>) -> Vec<String> {
    let face = page.face;
    let room = page.frame.0.saturating_sub(2 * page.margin);
    if face.units_per_em == 0 || face.width(line, page.size) <= room {
        return vec![line.to_owned()];
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let widths: Vec<u32> = words
        .iter()
        .map(|word| face.width(word, page.size))
        .collect();
    let space = face.width(" ", page.size);
    let breaks = if words.len() <= BALANCED_WORDS {
        best(&widths, space, room)
    } else {
        greedy(&widths, space, room)
    };
    breaks
        .into_iter()
        .map(|range| words[range].join(" "))
        .collect()
}

/// Les mots de largeurs `widths` en lignes de `most` pixels au plus,
/// chacune prenant tout ce qui y tient.
fn greedy(widths: &[u32], space: u32, most: u32) -> Vec<std::ops::Range<usize>> {
    let mut lines = Vec::new();
    let (mut first, mut span) = (0, 0);
    for (at, width) in widths.iter().enumerate() {
        let grown = if at == first {
            *width
        } else {
            span + space + width
        };
        if at > first && grown > most {
            lines.push(first..at);
            (first, span) = (at, *width);
        } else {
            span = grown;
        }
    }
    lines.push(first..widths.len());
    lines
}

#[cfg(test)]
mod tests;
