//! Ce que le geste du texte sur le moniteur dessine et mesure (SV-426) :
//! le cadre du bloc, sa poignée de coin et ses repères, et le passage des
//! fractions de la scène aux pixels du cadre.

use egui::{Pos2, Rect, Stroke, Ui, vec2};
use svarog_timeline::Ratio;

use super::block::Guide;
use super::stage::Stage;
use crate::look::ACCENT;

/// Le côté de la poignée du coin, en points.
pub(super) const KNOB: f32 = 10.0;

/// Le bloc `on_screen` encadré, sa poignée de coin et les repères qui le
/// tiennent.
pub(super) fn paint(ui: &Ui, stage: &Stage, (on_screen, guides): (Rect, &[Guide]), open: bool) {
    let painter = ui.painter_at(stage.rect.expand(KNOB));
    let stroke = Stroke::new(1.5, ACCENT);
    painter.rect_stroke(on_screen, 2.0, stroke, egui::StrokeKind::Outside);
    if open {
        let knob = Rect::from_center_size(on_screen.max, vec2(KNOB, KNOB));
        painter.rect_filled(knob, 2.0, ACCENT);
    }
    for guide in guides {
        let (from, to) = match *guide {
            Guide::Vertical(x) => (Pos2::new(x, 0.0), Pos2::new(x, stage.extent().y)),
            Guide::Horizontal(y) => (Pos2::new(0.0, y), Pos2::new(stage.extent().x, y)),
        };
        painter.line_segment(
            [stage.screen_of(from), stage.screen_of(to)],
            Stroke::new(1.0, ACCENT),
        );
    }
}

/// La position de `point` en fractions du cadre de `stage`, chaque
/// coordonnée au pixel le plus proche et dans l'image.
#[expect(
    clippy::cast_possible_truncation,
    reason = "un pixel du cadre, arrondi puis borné à ses dimensions"
)]
pub(super) fn position(point: Pos2, stage: &Stage) -> Option<(Ratio, Ratio)> {
    let extent = stage.extent();
    let pixel = |value: f32, side: f32| value.round().clamp(0.0, side) as i64;
    let side = |value: f32| u32::try_from(value as i64).ok();
    Some((
        Ratio::new(pixel(point.x, extent.x), side(extent.x)?).ok()?,
        Ratio::new(pixel(point.y, extent.y), side(extent.y)?).ok()?,
    ))
}

/// Une fraction en flottant, pour l'affichage seulement.
#[expect(
    clippy::cast_precision_loss,
    reason = "une position affichée, au point près"
)]
pub(super) fn fraction(ratio: Ratio) -> f32 {
    ratio.num() as f32 / ratio.den().get() as f32
}
