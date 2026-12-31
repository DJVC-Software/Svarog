use std::error::Error as StdError;

use svarog_timeline::{Animation, AnimationKind, IdGen, TextLayer, TextStyle, TimeRange, Timecode};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un calque de 2 à 4 s, ses gestes `entrance` et `exit` en demi-seconde.
fn layer(
    entrance: Option<AnimationKind>,
    exit: Option<AnimationKind>,
) -> Result<TextLayer, Box<dyn StdError>> {
    let range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(2, 1)?)?;
    let style: TextStyle = serde_json::from_str(
        r##"{"font_family":"DejaVu Sans","size_px":64,"color":"#ffffffff","outline":null,"background":null,"align":"Center"}"##,
    )?;
    let mut layer = TextLayer::new(IdGen::new().fresh()?, range, "Titre", style)?;
    let half = |kind| Animation::new(kind, Timecode::new(1, 2)?);
    layer.motion.entrance = entrance.map(half).transpose()?;
    layer.motion.exit = exit.map(half).transpose()?;
    Ok(layer)
}

fn clock() -> Clock {
    Clock {
        start: "2".to_owned(),
        end: "4".to_owned(),
    }
}

#[test]
fn a_still_layer_changes_nothing() -> TestResult {
    assert_eq!(moving(&layer(None, None)?, &clock()), Moving::default());
    Ok(())
}

#[test]
fn a_fade_in_raises_the_opacity_from_the_start_over_its_duration() -> TestResult {
    let moving = moving(&layer(Some(AnimationKind::Fade), None)?, &clock());
    assert_eq!(moving.alpha.as_deref(), Some("clip((t-2)/(1/2),0,1)"));
    assert_eq!(moving.scale, None);
    Ok(())
}

#[test]
fn a_fade_in_and_a_fade_out_multiply_their_opacities() -> TestResult {
    let both = layer(Some(AnimationKind::Fade), Some(AnimationKind::Fade))?;
    assert_eq!(
        moving(&both, &clock()).alpha.as_deref(),
        Some("clip((t-2)/(1/2),0,1)*clip((4-t)/(1/2),0,1)")
    );
    Ok(())
}

#[test]
fn a_pop_starts_a_quarter_larger_without_fading() -> TestResult {
    let moving = moving(&layer(Some(AnimationKind::Pop), None)?, &clock());
    assert_eq!(
        moving.scale.as_deref(),
        Some("(5/4-1/4*clip((t-2)/(1/2),0,1))")
    );
    assert_eq!(moving.alpha, None);
    Ok(())
}

#[test]
fn a_slide_up_enters_from_below_and_leaves_upwards() -> TestResult {
    let entering = moving(&layer(Some(AnimationKind::SlideUp), None)?, &clock());
    let leaving = moving(&layer(None, Some(AnimationKind::SlideUp))?, &clock());
    let below = entering.dy.ok_or("pas de décalage à l'entrée")?;
    let above = leaving.dy.ok_or("pas de décalage à la sortie")?;
    assert!(below.starts_with("(1*h/8"), "{below}");
    assert!(above.starts_with("(-1*h/8"), "{above}");
    assert_eq!(entering.dx, None);
    Ok(())
}

#[test]
fn a_typewriter_changes_no_expression() -> TestResult {
    let typed = layer(Some(AnimationKind::Typewriter), None)?;
    assert_eq!(moving(&typed, &clock()), Moving::default());
    Ok(())
}
