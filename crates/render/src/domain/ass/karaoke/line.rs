//! L'instant d'un mot dit (SV-424, SV-478) : chaque ligne du groupe à sa
//! place, le mot dit en réserve, puis le mot dit seul, par-dessus, à la
//! couleur d'accent et à son échelle.
//!
//! **Le mot dit grossit autour de son milieu** : à son échelle en hauteur,
//! d'au plus un cinquième d'espace en largeur (`widest`). Il empiète un
//! peu sur l'écart, comme dans la référence, et l'écart reste celui d'une
//! espace, dit ou non : aucun voisin ne bouge.
//!
//! Le plan l'écrit en valeurs (`plan.rs`) ; le script ASS en balises
//! (`write.rs`), la fenêtre en pixels.

use std::ops::Range;

use svarog_timeline::{Entrance, Karaoke};

use super::super::plan::{Beat, BeatLine, ENTRANCE_MS, POP_FROM, Spot};
use super::layout::Layout;
use super::words::Word;

/// La durée du saut du mot prononcé, en millisecondes.
const WORD_POP_MS: u32 = 90;
/// L'échelle d'où retombe le mot prononcé, en pour cent de la sienne.
const WORD_POP_FROM: i32 = 115;

/// Un groupe tel qu'il s'affiche : ses mots, l'instant où il quitte
/// l'image, leur place et l'image.
pub(super) struct Shown<'a> {
    pub(super) group: &'a [Word],
    pub(super) until: u64,
    pub(super) layout: Layout,
    pub(super) frame: (u32, u32),
}

/// L'instant du groupe où le mot de rang `spoken` est dit ; `None` s'il ne
/// dure rien.
pub(super) fn beat(shown: &Shown<'_>, spoken: usize, karaoke: Karaoke) -> Option<Beat> {
    let group = shown.group;
    let start = group[spoken].start;
    let end = group.get(spoken + 1).map_or(shown.until, |next| next.start);
    if end <= start {
        return None;
    }
    let entering = (spoken == 0).then_some(karaoke.entrance);
    let swing = if karaoke.word_pop {
        Some((WORD_POP_FROM, WORD_POP_MS))
    } else {
        (entering == Some(Entrance::Pop)).then_some((POP_FROM, ENTRANCE_MS))
    };
    let lines =
        shown.layout.lines.iter().map(|(words, bottom)| {
            line(group, words.clone(), spoken, (shown.frame.0 / 2, *bottom))
        });
    let cues =
        group.first().map_or(0, |word| word.cue)..group.last().map_or(0, |word| word.cue + 1);
    Some(Beat {
        start,
        end,
        cues,
        lines: lines.collect(),
        spot: Some(spot(shown, spoken, karaoke, swing)),
        entrance: entering,
        drawable: false,
        broken: false,
    })
}

/// La ligne des mots `words` du groupe, posée sur `at`, le mot `spoken`
/// en réserve s'il en est.
fn line(group: &[Word], words: Range<usize>, spoken: usize, at: (u32, u32)) -> BeatLine {
    let mut text = String::new();
    let mut hidden = None;
    for rank in words.clone() {
        if rank > words.start {
            text.push(' ');
        }
        let from = text.len();
        text.push_str(&group[rank].text);
        if rank == spoken {
            hidden = Some(from..text.len());
        }
    }
    BeatLine { text, at, hidden }
}

/// Le mot de rang `spoken`, centré sur sa réserve, à son échelle, partie
/// de `swing` s'il y en a un.
fn spot(shown: &Shown<'_>, spoken: usize, karaoke: Karaoke, swing: Option<(i32, u32)>) -> Spot {
    let layout = &shown.layout;
    let line = layout
        .lines
        .iter()
        .find(|(words, _)| words.contains(&spoken));
    let bottom = line.map_or(shown.frame.1, |(_, bottom)| *bottom);
    let middle = bottom.saturating_sub(layout.line_height / 2);
    let widest = widest(layout, spoken).max(100);
    let percent = karaoke.scale_percent.value();
    let wide = percent.min(widest);
    let swing = swing.map(|(from, ms)| {
        let start = ((wide * from / 100).min(widest), percent * from / 100);
        (start, ms)
    });
    Spot {
        text: shown.group[spoken].text.clone(),
        at: (layout.centers[spoken], middle),
        scale: (wide, percent),
        swing,
        accent: karaoke.accent,
    }
}

/// L'échelle horizontale la plus large du mot de rang `spoken`, en pour
/// cent : qu'il ne gagne pas plus d'un cinquième d'espace, un dixième de
/// chaque côté, sur l'écart qui le sépare de ses voisins.
fn widest(layout: &Layout, spoken: usize) -> i32 {
    let width = layout.widths.get(spoken).copied().unwrap_or(0).max(1);
    let gain = layout.space * 20 / width;
    100 + i32::try_from(gain).unwrap_or(0)
}
