//! La tête de lecture, à l'abscisse de son instant : sur un pixel entier,
//! et entre deux pixels ; et posée par la règle sur la trame la plus
//! proche du pointeur.

#![expect(clippy::float_cmp, reason = "l'abscisse attendue est exacte")]

use egui::accesskit::Role;
use egui::pos2;
use egui_kittest::kittest::Queryable;
use svarog_timeline::Timecode;

use super::{Sight, TEST_100, TEST_MEDIA, TestResult, ZERO, drawn, node, origin, scene};
use crate::domain::Viewport;

/// Les mutations qu'il tue, dans `window/marks.rs` : la tête de lecture
/// posée au bord gauche de la vue au lieu de son instant, et jamais
/// dessinée.
#[test]
fn the_playhead_is_drawn_at_its_instant() -> TestResult {
    let sight = Sight {
        view: Viewport::default(),
        playhead: Timecode::new(3, 1)?,
        ..Sight::default()
    };
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, sight);
    let origin = origin(&harness)?;
    let head = harness.get_by_role(Role::ProgressIndicator).rect();
    assert_eq!(head.center().x - origin, 120.0);
    Ok(())
}

/// La tête de lecture à 1/25 s, une trame à 25 i/s : à 40 pixels par
/// seconde, 1,6 pixel après le repère de l'instant zéro. Le bord gauche du
/// temps est un pixel entier, si bien que la différence se lit à un
/// centième près.
///
/// La mutation qu'il tue, dans `window/timeline.rs` : l'abscisse que rend
/// `Viewport::x_of` arrondie une seconde fois au pixel entier, qui pose la
/// tête de lecture à 2. L'épreuve d'avant ne la voit pas, ni aucune autre :
/// tous leurs instants tombent sur des pixels entiers.
#[test]
fn a_playhead_between_two_pixels_is_drawn_between_them() -> TestResult {
    let sight = Sight {
        view: Viewport::default(),
        playhead: Timecode::new(1, 25)?,
        ..Sight::default()
    };
    let harness = drawn(scene(TEST_100, TEST_MEDIA)?, sight);
    let origin = origin(&harness)?;
    let head = harness.get_by_role(Role::ProgressIndicator).rect();
    let after = head.center().x - origin;
    assert!((after - 1.6).abs() < 0.01, "{after}");
    Ok(())
}

/// Un clic dans la règle à 12 pixels du bord gauche, 3/10 s, pose la tête
/// de lecture sur la trame la plus proche à 24 i/s, 7/24 s, à 11,67
/// pixels ; un glissé jusqu'à 52 pixels, 13/10 s, la mène sur 31/24 s, à
/// 51,67. Aucune opération n'en sort.
///
/// Les mutations qu'il tue, dans `window/timeline.rs` : l'instant sous le
/// pointeur pris tel quel, hors trame, à 12 et 52 ; la règle qui ne pose
/// rien au glissé, la tête restée à 11,67 (`window/ruler.rs`).
#[test]
fn the_ruler_puts_the_playhead_on_the_nearest_frame() -> TestResult {
    let mut harness = drawn(scene(TEST_100, TEST_MEDIA)?, Sight::default());
    let origin = origin(&harness)?;
    let band = node(&harness, ZERO)?.rect().center().y;
    let head = |harness: &super::Harness<'_, super::Drawn>| {
        harness
            .get_by_role(Role::ProgressIndicator)
            .rect()
            .center()
            .x
            - origin
    };
    harness.drag_at(pos2(origin + 12.0, band));
    harness.step();
    let clicked = head(&harness);
    assert!((clicked - 11.667).abs() < 0.01, "{clicked}");
    for x in [20.0, 36.0, 52.0] {
        harness.hover_at(pos2(origin + x, band));
    }
    harness.drop_at(pos2(origin + 52.0, band));
    harness.step();
    let dragged = head(&harness);
    assert!((dragged - 51.667).abs() < 0.01, "{dragged}");
    assert!(harness.state().edits.is_empty());
    Ok(())
}
