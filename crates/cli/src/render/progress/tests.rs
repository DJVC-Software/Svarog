//! La mise en forme d'un bloc, et le rapporteur qui choisit laquelle.
//!
//! Le rapporteur s'éprouve sur un `Vec<u8>` : sous un lanceur de tests,
//! stderr est un tube, donc toujours `Form::Lines`, et le bras de la barre
//! — le choix de la forme, la clôture de la ligne — ne serait jamais joué.

use std::error::Error as StdError;

use svarog_timeline::{Ratio, Timecode};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Ce que le rapporteur a écrit.
fn written(out: Vec<u8>) -> Result<String, Box<dyn StdError>> {
    Ok(String::from_utf8(out)?)
}

/// Un bloc mesuré : presque la moitié, à un peu plus que le temps réel.
fn measured() -> Result<Progress, Box<dyn StdError>> {
    Ok(Progress {
        frame: 120,
        fps: Some(Ratio::new(2_497, 100)?),
        out_time: Timecode::new(24, 5)?,
        percent: Some(Percent::new(48)?),
        speed: Some(Ratio::new(51, 50)?),
    })
}

/// Un bloc que ffmpeg n'a pas encore mesuré.
fn unmeasured() -> Result<Progress, Box<dyn StdError>> {
    Ok(Progress {
        frame: 0,
        fps: None,
        out_time: Timecode::new(0, 1)?,
        percent: None,
        speed: None,
    })
}

#[test]
fn the_gauge_fills_in_proportion_and_the_bar_names_the_measures() -> TestResult {
    assert_eq!(
        bar(&measured()?),
        "[##############................]  48 %  00:00:04.800    1.02x"
    );
    Ok(())
}

#[test]
fn an_unmeasured_block_draws_an_empty_gauge_and_keeps_the_width() -> TestResult {
    let empty = bar(&unmeasured()?);
    assert_eq!(
        empty,
        "[..............................]   - %  00:00:00.000        -"
    );
    assert_eq!(
        empty.chars().count(),
        bar(&measured()?).chars().count(),
        "une barre plus courte laisserait la fin de la précédente à l'écran"
    );
    Ok(())
}

/// La jauge pleine écrite en toutes lettres, comme celle de 48 % : la
/// composer de `DONE` et de `CELLS` relirait les constantes que le code
/// lit, et n'affirmerait plus rien d'elles.
#[test]
fn a_finished_render_fills_every_cell() -> TestResult {
    let mut block = measured()?;
    block.percent = Some(Percent::new(100)?);
    assert_eq!(
        bar(&block),
        "[##############################] 100 %  00:00:04.800    1.02x"
    );
    Ok(())
}

#[test]
fn a_speed_is_written_in_hundredths_without_a_float() {
    assert_eq!(speed_cell(51, 50), "1.02x");
    assert_eq!(speed_cell(1, 1), "1.00x");
    assert_eq!(speed_cell(1, 3), "0.33x");
    assert_eq!(speed_cell(1_234, 100), "12.34x");
}

#[test]
fn a_bar_rewrites_the_previous_one_in_place() -> TestResult {
    let mut out = Vec::new();
    write_bar(&mut out, &measured()?)?;
    let written = String::from_utf8(out)?;
    assert_eq!(written, format!("\r{}", bar(&measured()?)));
    assert!(!written.ends_with('\n'), "{written:?}");
    Ok(())
}

#[test]
fn a_progress_line_is_one_json_object_carrying_the_domain_block() -> TestResult {
    let block = measured()?;
    let mut out = Vec::new();
    write_line(&mut out, &block)?;
    let written = String::from_utf8(out)?;
    assert_eq!(written.lines().count(), 1, "{written}");
    let parsed: serde_json::Value = serde_json::from_str(&written)?;
    assert_eq!(parsed["progress"]["percent"], 48);
    assert_eq!(
        serde_json::from_value::<Progress>(parsed["progress"].clone())?,
        block
    );
    Ok(())
}

/// Un terminal reçoit des barres, et une seule ligne close à la fin : un
/// rapporteur qui écrirait des lignes JSON, ou qui oublierait sa clôture,
/// fait tomber ce test.
#[test]
fn a_bar_reporter_rewrites_one_line_and_closes_it_once() -> TestResult {
    let mut out = Vec::new();
    let mut reporter = Reporter::in_form(Form::Bar);
    reporter.show_on(&mut out, measured()?)?;
    reporter.show_on(&mut out, unmeasured()?)?;
    reporter.finish_on(&mut out)?;
    // Une clôture de plus n'écrit rien : la barre n'est plus à l'écran.
    reporter.finish_on(&mut out)?;
    assert_eq!(
        written(out)?,
        format!("\r{}\r{}\n", bar(&measured()?), bar(&unmeasured()?))
    );
    Ok(())
}

/// Hors terminal, un objet JSON par bloc et **rien** à la clôture : un
/// saut de ligne de plus couperait en deux la dernière ligne relue.
#[test]
fn a_line_reporter_writes_one_object_per_block_and_closes_nothing() -> TestResult {
    let mut out = Vec::new();
    let mut reporter = Reporter::in_form(Form::Lines);
    reporter.show_on(&mut out, measured()?)?;
    reporter.finish_on(&mut out)?;
    let written = written(out)?;
    assert_eq!(written.lines().count(), 1, "{written}");
    assert!(written.starts_with('{'), "{written}");
    Ok(())
}

/// Rien n'a été montré : il n'y a pas de barre à clore.
#[test]
fn a_reporter_that_drew_nothing_closes_nothing() -> TestResult {
    let mut out = Vec::new();
    Reporter::in_form(Form::Bar).finish_on(&mut out)?;
    assert!(out.is_empty(), "{out:?}");
    Ok(())
}
