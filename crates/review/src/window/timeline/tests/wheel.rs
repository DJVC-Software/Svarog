//! La molette sur la scène dessinée : elle décale la vue de ses points, et,
//! sous Ctrl, la zoome d'un cran autour du pointeur.
//!
//! Les attendus sont écrits à la main depuis le projet de test : plan1
//! sur [0 s, 3 s), plan2 sur [3 s, 6 s), à 40 pixels par seconde avant le
//! zoom, 80 après un cran.

use std::error::Error as StdError;

use egui::{Event, Modifiers, MouseWheelUnit, TouchPhase, Vec2, pos2, vec2};
use egui_kittest::Harness;

use super::{Drawn, Sight, TEST_100, TEST_MEDIA, TestResult, drawn, from, node, origin, scene};

/// Un événement de molette.
fn wheel(unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> Event {
    Event::MouseWheel {
        unit,
        delta,
        phase: TouchPhase::Move,
        modifiers,
    }
}

/// Une image de molette sans Ctrl, qui déplace le contenu de `points` vers
/// le bas : négatifs, ils font avancer la vue.
fn roll(points: f32) -> Event {
    wheel(MouseWheelUnit::Point, vec2(0.0, points), Modifiers::NONE)
}

/// Le projet de test dessiné, le pointeur posé `x` pixels après le bord
/// gauche du temps et `y` pixels sous le haut de V1 ; et ce bord.
fn pointed(x: f32, y: f32) -> Result<(Harness<'static, Drawn>, f32), Box<dyn StdError>> {
    let mut harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    let top = node(&harness, "V1")?.rect().top();
    harness.hover_at(pos2(origin + x, top + y));
    harness.step();
    Ok((harness, origin))
}

/// L'étendue de `label` depuis `origin`.
fn span(harness: &Harness<'_, Drawn>, origin: f32, label: &str) -> Result<(f32, f32), String> {
    Ok(from(origin, node(harness, label)?.rect()))
}

/// Seize images de 2,5 points : 40 pixels, une seconde.
///
/// Les mutations qu'il tue, dans `window/input.rs` : chaque image arrondie
/// sans garder sa fraction, 48 pixels ; ou tronquée, 32 ; la molette lue à
/// l'envers, et la vue retenue à zéro ; la molette jamais lue.
#[test]
fn the_wheel_moves_the_view_by_its_points_fractions_kept() -> TestResult {
    let (mut harness, origin) = pointed(200.0, 10.0)?;
    for _ in 0..16 {
        harness.event(roll(-2.5));
        harness.step();
    }
    assert_eq!(span(&harness, origin, "plan1.mp4")?, (-40.0, 80.0));
    assert_eq!(span(&harness, origin, "plan2.mp4")?, (80.0, 200.0));
    Ok(())
}

/// Le pointeur sur la coupe de 3 s : un cran de molette sous Ctrl double
/// l'échelle, et la coupe reste sous lui ; un cran en sens inverse rend la
/// vue d'avant.
///
/// Les mutations qu'il tue, dans `window/input.rs` : le zoom autour du
/// bord gauche au lieu du pointeur, qui pose plan2 à 240 ; les deux sens
/// inversés ; un cran de zoom par image où egui lisse le cran de molette ;
/// le cran de zoom jamais pris.
#[test]
fn ctrl_and_the_wheel_zoom_one_step_around_the_pointer() -> TestResult {
    let (mut harness, origin) = pointed(120.0, 10.0)?;
    let notch = |lines: f32| wheel(MouseWheelUnit::Line, vec2(0.0, lines), Modifiers::CTRL);
    harness.event(notch(1.0));
    harness.run_steps(4);
    assert_eq!(span(&harness, origin, "plan2.mp4")?, (120.0, 360.0));
    assert_eq!(span(&harness, origin, "plan1.mp4")?, (-120.0, 120.0));
    harness.event(notch(-1.0));
    harness.run_steps(4);
    assert_eq!(span(&harness, origin, "plan2.mp4")?, (120.0, 240.0));
    Ok(())
}

/// Le pointeur sous la dernière piste, hors de la vue : la molette n'y
/// décale rien.
///
/// La mutation qu'il tue, dans `window/timeline.rs` : la molette lue où
/// que soit le pointeur.
#[test]
fn the_wheel_off_the_timeline_moves_nothing() -> TestResult {
    let (mut harness, origin) = pointed(200.0, 150.0)?;
    for _ in 0..4 {
        harness.event(roll(-5.0));
        harness.step();
    }
    assert_eq!(span(&harness, origin, "plan1.mp4")?, (0.0, 120.0));
    Ok(())
}
