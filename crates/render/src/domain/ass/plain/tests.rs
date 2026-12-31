//! La coupure et la place des répliques hors karaoké.

use std::collections::BTreeMap;

use super::*;

/// Une police de cadratin 1000, de hauteur libass 1150, où chaque lettre
/// avance d'un demi-cadratin et l'espace d'un quart.
fn face() -> FaceMetrics {
    let mut advances: BTreeMap<char, u16> = ('a'..='z').map(|glyph| (glyph, 500)).collect();
    advances.insert(' ', 250);
    FaceMetrics {
        units_per_em: 1000,
        line_units: 1150,
        weight: 400,
        advances,
    }
}

fn texts(line: &str, face: &FaceMetrics) -> Vec<String> {
    let page = Page {
        frame: (1000, 1000),
        size: 100,
        margin: 100,
        face,
        heights: &Heights::NONE,
    };
    wrapped(line, &page)
}

#[test]
fn a_line_that_fits_stays_as_written() {
    assert_eq!(texts("abc def", &face()), ["abc def"]);
}

#[test]
fn a_line_too_wide_breaks_in_balanced_lines() {
    // 800 px entre les marges, 50 par lettre, 25 par espace : deux
    // lignes, la plus large des deux le moins possible.
    assert_eq!(
        texts("aaaa bbbb cccc dddd eeee", &face()),
        ["aaaa bbbb", "cccc dddd eeee"]
    );
}

#[test]
fn without_measures_libass_wraps_as_before() {
    let line = "aaaa bbbb cccc dddd eeee";
    assert_eq!(texts(line, &FaceMetrics::default()), [line]);
}

#[test]
fn a_greedy_break_fills_each_line() {
    assert_eq!(greedy(&[300, 300, 300], 25, 700), [0..2, 2..3]);
}

#[test]
fn the_last_line_sits_on_the_margin_and_the_others_above() {
    let face = face();
    let page = Page {
        frame: (1000, 1000),
        size: 100,
        margin: 100,
        face: &face,
        heights: &Heights::NONE,
    };
    let lines = placed(vec!["a".to_owned(), "b".to_owned()], &page, 100);
    let at: Vec<(u32, u32)> = lines.iter().map(|line| line.at).collect();
    assert_eq!(at, [(500, 785), (500, 900)]);
}
