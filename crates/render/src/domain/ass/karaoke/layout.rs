//! Où chaque mot d'un groupe se pose (SV-477, SV-478) : les lignes, coupées
//! à la largeur permise, et le milieu de chaque mot.
//!
//! **La coupure est équilibrée** : un groupe qui tient sur une ligne y
//! reste ; sinon il prend le moins de lignes possible, et parmi les
//! coupures de ce nombre de lignes, celle qui laisse le moins de mots seuls
//! sur leur ligne, puis la ligne la plus large la plus étroite. Un mot
//! plus large que la place prend sa ligne à lui.
//!
//! **L'écart entre deux mots est toujours une espace**, mot dit ou non :
//! aucune place n'est réservée au grossissement. Le mot dit grossit autour
//! de son milieu, en hauteur à son échelle, en largeur d'au plus un
//! cinquième d'espace (`line.rs`) : il empiète un peu sur l'écart, sans
//! jamais déplacer ses voisins.
//!
//! **Les places sont celles de libass** : une ligne est centrée sur le
//! milieu de l'image (`\an2\pos`), la dernière posée sur la marge du bas,
//! les autres au-dessus d'elle d'une hauteur de ligne chacune — le corps
//! que libass reçoit. Le milieu d'un mot se calcule sur l'avance de ses
//! glyphes, sans crénage : quelques pixels d'écart au plus avec ce que
//! libass compose.

use std::ops::Range;

use super::Room;
use super::words::Word;

/// Un groupe posé : ses lignes, et le milieu de chaque mot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Layout {
    /// Les mots de chaque ligne, et le bas de la ligne en pixels.
    pub(super) lines: Vec<(Range<usize>, u32)>,
    /// Le milieu de chaque mot, en pixels depuis la gauche.
    pub(super) centers: Vec<u32>,
    /// La hauteur d'une ligne.
    pub(super) line_height: u32,
    /// La largeur de chaque mot, en pixels.
    pub(super) widths: Vec<u32>,
    /// La largeur d'une espace.
    pub(super) space: u32,
}

/// Le groupe `group` posé dans `room`, ses lignes larges de `percent` %
/// de l'image au plus.
pub(super) fn layout(group: &[Word], room: &Room<'_>, percent: i32) -> Layout {
    let (width, height) = room.frame;
    let widths: Vec<u32> = group.iter().map(|word| room.width(&word.text)).collect();
    let space = room.width(" ");
    let most = width * u32::try_from(percent.clamp(1, 100)).unwrap_or(100) / 100;
    let breaks = best(&widths, space, most);
    let line_height = room.face.ass_size(room.size);
    let bottom = height.saturating_sub(room.margin);
    let count = u32::try_from(breaks.len()).unwrap_or(1);
    let mut lines = Vec::with_capacity(breaks.len());
    let mut centers = vec![0; group.len()];
    for (rank, words) in breaks.into_iter().enumerate() {
        let above = count - 1 - u32::try_from(rank).unwrap_or(0);
        let span = extent(&widths[words.clone()], space);
        let mut left = (width / 2).saturating_sub(span / 2);
        for at in words.clone() {
            centers[at] = left + widths[at] / 2;
            left += widths[at] + space;
        }
        lines.push((words, bottom.saturating_sub(above * line_height)));
    }
    Layout {
        lines,
        centers,
        line_height,
        widths,
        space,
    }
}

/// La largeur d'une ligne de mots de largeurs `widths`.
fn extent(widths: &[u32], space: u32) -> u32 {
    let gaps = u32::try_from(widths.len().saturating_sub(1)).unwrap_or(0);
    widths.iter().sum::<u32>() + space * gaps
}

/// La meilleure coupure des mots de largeurs `widths` en lignes de `most`
/// pixels au plus (voir l'en-tête).
pub(in crate::domain::ass) fn best(widths: &[u32], space: u32, most: u32) -> Vec<Range<usize>> {
    let count = widths.len();
    for lines in 1..=count {
        let fitting = splits(count, lines)
            .into_iter()
            .filter(|split| {
                split
                    .iter()
                    .all(|line| line.len() == 1 || extent(&widths[line.clone()], space) <= most)
            })
            .min_by_key(|split| {
                let alone = split.iter().filter(|line| line.len() == 1).count();
                let widest = split
                    .iter()
                    .map(|line| extent(&widths[line.clone()], space));
                (alone, widest.max().unwrap_or(0))
            });
        if let Some(split) = fitting {
            return split;
        }
    }
    std::iter::once(0..count).collect()
}

/// Toutes les coupures de `count` mots en `lines` lignes non vides.
fn splits(count: usize, lines: usize) -> Vec<Vec<Range<usize>>> {
    if lines == 1 {
        return vec![vec![0..count]];
    }
    let mut found = Vec::new();
    for first in 1..=count.saturating_sub(lines - 1) {
        for rest in splits(count - first, lines - 1) {
            let mut split: Vec<Range<usize>> = std::iter::once(0..first).collect();
            split.extend(
                rest.into_iter()
                    .map(|line| line.start + first..line.end + first),
            );
            found.push(split);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_words_that_fit_stay_on_one_line() {
        let whole: Vec<Range<usize>> = std::iter::once(0..3).collect();
        assert_eq!(best(&[250, 250, 250], 30, 864), whole);
    }

    #[test]
    fn a_group_too_wide_breaks_in_balanced_lines_without_a_lone_word() {
        // « LAVA HATES CONFIDENCE » : deux lignes, jamais un mot seul en
        // tête quand le dernier peut rester avec un autre.
        assert_eq!(best(&[250, 330, 600, 200], 30, 864), [0..2, 2..4]);
    }

    #[test]
    fn a_word_wider_than_the_room_takes_its_own_line() {
        assert_eq!(best(&[200, 1000], 30, 864), [0..1, 1..2]);
    }

    #[test]
    fn every_split_of_four_words_in_two_lines_is_listed() {
        assert_eq!(splits(4, 2).len(), 3);
        assert_eq!(splits(5, 3).len(), 6);
    }
}
