use std::error::Error as StdError;

use svarog_timeline::{Animation, IdGen, TextStyle};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// « abc » de 0 à 2 s, sa machine à écrire en 3/10 s à l'entrée si
/// `typed`.
fn layer(typed: bool) -> Result<TextLayer, Box<dyn StdError>> {
    let range = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let style: TextStyle = serde_json::from_str(
        r##"{"font_family":"DejaVu Sans","size_px":64,"color":"#ffffffff","outline":null,"background":null,"align":"Center"}"##,
    )?;
    let mut layer = TextLayer::new(IdGen::new().fresh()?, range, "abc", style)?;
    if typed {
        let typing = Animation::new(AnimationKind::Typewriter, Timecode::new(3, 10)?)?;
        layer.motion.entrance = Some(typing);
    }
    Ok(layer)
}

#[test]
fn a_layer_without_typewriter_is_one_piece_with_its_visibility() -> TestResult {
    let layer = layer(false)?;
    let pieces = pieces(&layer, layer.range, layer.range)?;
    assert_eq!(
        pieces,
        [Piece {
            text: "abc".to_owned(),
            enable: "gte(t,0)*lt(t,2)".to_owned(),
            span: (0, 2_000_000),
        }]
    );
    Ok(())
}

#[test]
fn a_typewriter_shows_one_more_character_at_each_step_then_the_whole() -> TestResult {
    let layer = layer(true)?;
    let pieces = pieces(&layer, layer.range, layer.range)?;
    let written: Vec<(&str, &str)> = pieces
        .iter()
        .map(|piece| (piece.text.as_str(), piece.enable.as_str()))
        .collect();
    let all = "gte(t,0)*lt(t,2)";
    assert_eq!(
        written,
        [
            ("a", &*format!("{all}*gte(t,0)*lt(t,0.1)")),
            ("ab", &*format!("{all}*gte(t,0.1)*lt(t,0.2)")),
            ("abc", &*format!("{all}*gte(t,0.2)*lt(t,0.3)")),
            ("abc", &*format!("{all}*gte(t,0.3)*lt(t,2)")),
        ]
    );
    Ok(())
}

#[test]
fn a_long_text_types_in_at_most_twenty_four_steps() -> TestResult {
    let mut layer = layer(true)?;
    layer.set_content("x".repeat(100))?;
    let pieces = pieces(&layer, layer.range, layer.range)?;
    assert_eq!(pieces.len(), STEPS + 1);
    assert_eq!(pieces[STEPS - 1].text.len(), 100);
    Ok(())
}

#[test]
fn a_typewriter_out_removes_the_characters_backwards() -> TestResult {
    let mut layer = layer(false)?;
    let typing = Animation::new(AnimationKind::Typewriter, Timecode::new(3, 10)?)?;
    layer.motion.exit = Some(typing);
    let pieces = pieces(&layer, layer.range, layer.range)?;
    let texts: Vec<&str> = pieces.iter().map(|piece| piece.text.as_str()).collect();
    assert_eq!(texts, ["abc", "abc", "ab", "a"]);
    Ok(())
}
