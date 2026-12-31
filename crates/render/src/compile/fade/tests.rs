//! Le découpage des pièces en suites, et les poignées que les fondus y
//! posent.
//!
//! Chaque cas se lit sur une écriture compacte : une suite par groupe,
//! chaque pièce précédée de sa poignée de tête et suivie de celle de
//! queue — `<1/4 [2/1, 5/1)` pour une pièce qui lit un quart de seconde
//! avant son début.

use std::error::Error as StdError;

use svarog_timeline::TransitionKind;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// `num / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// `[start, end)` en secondes entières.
fn span(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(at(start, 1)?, at(end - start, 1)?)?)
}

/// Un fondu d'une demi-seconde posé sur `cut` secondes.
fn fade(cut: i64) -> Result<Fade, Box<dyn StdError>> {
    Ok(Fade {
        cut: at(cut, 1)?,
        kind: TransitionKind::CrossFade,
        duration: at(1, 2)?,
        head: at(1, 4)?,
        tail: at(1, 4)?,
        offset: at(cut * 4 - 1, 4)?,
    })
}

/// Les suites de `pieces` sous `fades`, écrites une par chaîne.
fn shaped(pieces: &[TimeRange], fades: &[Fade]) -> Vec<String> {
    runs(pieces, fades)
        .iter()
        .map(|run| {
            let parts: Vec<String> = run.parts.iter().map(written).collect();
            format!("{}:{}", run.first, parts.join(" "))
        })
        .collect()
}

/// Une pièce et ses poignées.
fn written(part: &Part) -> String {
    let head = part.head.map_or_else(String::new, |h| format!("<{h:?} "));
    let tail = part.tail.map_or_else(String::new, |t| format!(" >{t:?}"));
    format!("{head}{:?}{tail}", part.range)
}

#[test]
fn without_a_fade_every_piece_is_one_run_without_handles() -> TestResult {
    let pieces = [span(0, 2)?, span(2, 5)?];
    assert_eq!(shaped(&pieces, &[]), ["0:[0/1, 2/1) [2/1, 5/1)"]);
    Ok(())
}

#[test]
fn a_fade_splits_the_pieces_at_its_cut_and_handles_the_two_ends() -> TestResult {
    let pieces = [span(0, 2)?, span(2, 5)?];
    assert_eq!(
        shaped(&pieces, &[fade(2)?]),
        ["0:[0/1, 2/1) >1/4", "1:<1/4 [2/1, 5/1)"]
    );
    Ok(())
}

#[test]
fn only_the_outer_pieces_of_a_run_carry_a_handle() -> TestResult {
    // Une suite de trois pièces entre deux fondus : les deux du milieu
    // n'ont rien, et c'est ce qui garde une timeline sans fondu
    // identique à l'octet.
    let pieces = [
        span(0, 1)?,
        span(1, 2)?,
        span(2, 3)?,
        span(3, 4)?,
        span(4, 5)?,
    ];
    assert_eq!(
        shaped(&pieces, &[fade(1)?, fade(4)?]),
        [
            "0:[0/1, 1/1) >1/4",
            "1:<1/4 [1/1, 2/1) [2/1, 3/1) [3/1, 4/1) >1/4",
            "4:<1/4 [4/1, 5/1)"
        ]
    );
    Ok(())
}

#[test]
fn a_run_of_one_piece_between_two_fades_carries_both_handles() -> TestResult {
    let pieces = [span(0, 2)?, span(2, 3)?, span(3, 5)?];
    assert_eq!(
        shaped(&pieces, &[fade(2)?, fade(3)?]),
        [
            "0:[0/1, 2/1) >1/4",
            "1:<1/4 [2/1, 3/1) >1/4",
            "2:<1/4 [3/1, 5/1)"
        ]
    );
    Ok(())
}

#[test]
fn the_rank_of_the_first_piece_of_each_run_is_kept() -> TestResult {
    // `audio.rs` y reprend l'entrée que la branche image de la même
    // pièce a ouverte : un rang faux lui donnerait le fichier du voisin.
    let pieces = [span(0, 1)?, span(1, 2)?, span(2, 3)?];
    let runs = runs(&pieces, &[fade(2)?]);
    let firsts: Vec<usize> = runs.iter().map(|run| run.first).collect();
    assert_eq!(firsts, [0, 2]);
    let counts: Vec<usize> = runs.iter().map(|run| run.parts.len()).collect();
    assert_eq!(counts, [2, 1]);
    Ok(())
}

#[test]
fn a_piece_lasts_its_range_plus_its_handles() -> TestResult {
    let bare = Part::whole(span(2, 5)?);
    assert_eq!(bare.duration()?, at(3, 1)?);
    let both = Part {
        range: span(2, 5)?,
        head: Some(at(1, 4)?),
        tail: Some(at(1, 2)?),
    };
    assert_eq!(both.duration()?, at(15, 4)?, "3 + 1/4 + 1/2");
    Ok(())
}
