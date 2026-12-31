//! La règle sur la scène dessinée : ses repères tombent sur des secondes
//! rondes depuis le bord gauche de la vue, défilée ou zoomée.

use egui::Shape;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_timeline::Timecode;

use super::{Drawn, Sight, TEST_100, TEST_MEDIA, TestResult, ZERO, drawn, origin, scene};

use crate::domain::{Extent, Viewport, ZoomStep};

/// Les étiquettes de la règle, dans l'ordre, avec leur abscisse depuis
/// `origin`.
fn ticks(harness: &Harness<'_, Drawn>, origin: f32) -> Vec<(String, f32)> {
    harness
        .query_all_by_role(Role::Label)
        .filter_map(|tick| Some((tick.value()?, tick.rect().left() - origin)))
        .filter(|(label, _)| label.starts_with("00:"))
        .collect()
}

/// Les mutations qu'il tue, dans `window/ruler.rs` : le premier repère
/// arrondi vers le bas, qui en pose un avant le bord gauche ; la règle qui
/// ignore le défilement ; l'intervalle choisi sans l'échelle, qui garde
/// 5 s à 1 pixel par seconde.
#[test]
fn the_ruler_marks_round_seconds_from_the_left_edge() -> TestResult {
    let scene = scene(TEST_100, TEST_MEDIA)?;
    let extent = Extent {
        start: Timecode::ZERO,
        end: Timecode::new(3_600, 1)?,
    };
    let mut harness = drawn(scene, Sight::default());
    let origin = origin(&harness)?;
    let first: Vec<(String, f32)> = ticks(&harness, origin).into_iter().take(3).collect();
    let at = |label: &str, x: f32| (label.to_owned(), x);
    assert_eq!(
        first,
        [
            at(ZERO, 0.0),
            at("00:00:05.000", 200.0),
            at("00:00:10.000", 400.0)
        ]
    );
    harness.state_mut().sight.view = Viewport::default().scrolled(40, extent);
    harness.run();
    let scrolled: Vec<(String, f32)> = ticks(&harness, origin).into_iter().take(2).collect();
    assert_eq!(
        scrolled,
        [at("00:00:05.000", 160.0), at("00:00:10.000", 360.0)]
    );
    let far = (0..5).fold(Viewport::default(), |view, _| {
        view.zoomed(ZoomStep::Out, 0, extent)
    });
    harness.state_mut().sight.view = far;
    harness.run();
    let far: Vec<(String, f32)> = ticks(&harness, origin).into_iter().take(3).collect();
    assert_eq!(
        far,
        [
            at(ZERO, 0.0),
            at("00:02:00.000", 120.0),
            at("00:04:00.000", 240.0)
        ]
    );
    Ok(())
}

/// Le bord gauche du texte `label` que la dernière image a peint.
fn painted(harness: &Harness<'_, Drawn>, label: &str) -> Option<f32> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Text(text) if text.galley.text() == label => Some(text.pos.x),
            _ => None,
        })
}

/// La tête de lecture à l'instant zéro, comme à l'ouverture : le libellé
/// du premier repère commence après sa tête, large de 12 points, au lieu
/// de passer dessous (SV-466).
///
/// La mutation qu'il tue, dans `window/ruler.rs` : le libellé collé à son
/// repère, à 5 points, sous la tête.
#[test]
fn the_first_ruler_label_starts_after_the_playhead_head() -> TestResult {
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let head = harness
        .get_by_role(Role::ProgressIndicator)
        .rect()
        .center()
        .x;
    let label = painted(&harness, ZERO).ok_or("libellé non peint")?;
    assert!(label - head > 6.0, "libellé à {} de la tête", label - head);
    Ok(())
}
